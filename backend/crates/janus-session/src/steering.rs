//! What the person does to a running turn: steering a message into it, interrupting it,
//! taking the session over or handing it back, and switching its controls.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::messages::Taken;
use crate::*;
use anyhow::{Result, bail};
use janus_base::text::clip;
use janus_base::zh;
use janus_model::dispatch::{Stopped, Stopper};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, ev};
use janus_model::session::delivery::Delivery;
use serde_json::json;

/// How a running turn is stopped.
enum Stop<'a> {
    /// It waits for the next word: by whoever stopped it, when not the person there.
    Turn(Option<&'a Stopper>),
    /// The person ends the subtask with the result so far.
    Finish,
}

/// `session.interrupted`: a turn stopped by `by`, or by the person there.
pub(crate) fn interrupted(by: Option<&Stopper>, finish: bool, unread: bool) -> Ev {
    let mut e = Stopper::event(by, Stopped::Turn);
    let data = e.data.get_or_insert_with(|| json!({}));
    (data["finish"], data["unread"]) = (json!(finish), json!(unread));
    e
}

impl Sessions {
    /// Put a message into the turn that is already running, through the agreed
    /// `_session/steering` extension. `promptRequired` keeps an idle session's input here, so the
    /// normal prompt flow still owns the next turn. `injected` is not yet read: Codex reads it at once,
    /// Claude Code when the tool call under way returns.
    pub(crate) async fn steer_into_turn<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        text: &str,
    ) -> Steered {
        let asked = conn.exchange(
            "_session/steering",
            json!({
                "sessionId": sid,
                "prompt": self.prompt_blocks(h, conn, text),
                "_meta": { "steering": { "idleBehavior": "promptRequired" } }
            }),
            Some(self.cfg.steer_timeout),
        );
        match asked.await {
            crate::acp::client::Exchange::Answered(r) if r["outcome"] == "injected" => Steered::Injected,
            crate::acp::client::Exchange::Answered(_) => Steered::Idle,
            crate::acp::client::Exchange::Failed(_) => Steered::Refused,
            crate::acp::client::Exchange::Unknown(_) => Steered::Unsure,
        }
    }

    /// A message steered into the turn that the agent did not confirm: it may have it, so it is
    /// not sent again; the person sees that it may not have gone in.
    fn steered_unsure<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, id: &str) {
        let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let mut e = crate::messages::routed_event(ctx.member, subtask, n, id, Delivery::Steer);
        e.text = zh!("没等到 {} 确认插话", ctx.member);
        if let Some(d) = e.data.as_mut() {
            d["unconfirmed"] = json!(true);
        }
        self.emit(h, e);
    }

    /// The agent took a steered message into the running turn.
    pub(crate) fn delivered_steer<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, id: &str) {
        self.emit(
            h,
            ev(EventKind::MessageDelivered, Actor::Janus, zh!("{} 已经读到插入的消息", ctx.member))
                .to(Actor::of(ctx.member))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({ "ids": [id], "applied": true })),
        );
    }

    /// Offer message `m` to the running turn when `offered`: whether the agent has it (taken in, or
    /// maybe taken, unconfirmed); if not, it is the caller's to place.
    pub(crate) async fn steer_in<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        offered: bool,
        m: &Msg,
        ctx: &Ctx<'_>,
    ) -> bool {
        let steered = if offered { self.steer_into_turn(h, conn, sid, &m.text).await } else { Steered::Refused };
        match steered {
            Steered::Injected => {
                let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
                self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Steer);
                self.delivered_steer(h, ctx, &m.id);
                true
            }
            Steered::Unsure => {
                self.steered_unsure(h, ctx, &m.id);
                true
            }
            Steered::Idle | Steered::Refused => false,
        }
    }

    /// Stop the running turn so message `id` goes in as the next prompt, as soon as the turn
    /// returns. Under takeover the person decides when the agent goes on, so it waits there.
    async fn cut_turn_for<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        c: &mut Control,
        id: &str,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        let held = c.held_by_person();
        if !held {
            conn.notify("session/cancel", json!({ "sessionId": sid })).await?;
            self.stop_subagents(h, conn).await;
            c.interrupted = true;
        }
        let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        let delivery = if held { Delivery::Queued } else { Delivery::Interrupt };
        self.route_message(h, ctx.member, subtask, n, id, delivery);
        Ok(())
    }

    /// Stop the running turn for the person, or whoever `stop` says: they hold the session after it (a chat has no
    /// takeover and just waits for the next message), or, with `Stop::Finish`, the subtask ends with the
    /// result so far.
    async fn stop_turn<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        c: &mut Control,
        ctx: &Ctx<'_>,
        stop: Stop<'_>,
    ) -> Result<()> {
        let (by, finish) = match stop {
            Stop::Turn(by) => (by, false),
            Stop::Finish => (None, true),
        };
        let (member, subtask, n) = (ctx.member, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        conn.notify("session/cancel", json!({ "sessionId": sid })).await?;
        c.interrupted = true;
        // Without takeover (a Solo), stopping its turn leaves it waiting for the next message.
        if finish {
            c.set_hold(h, Hold::Finish);
        } else if h.takes_over() && !c.held_by_person() {
            c.set_hold(h, Hold::Person);
        }
        // What whoever dispatched this one said is stopped with it, and waits for their next word.
        let mut unread = false;
        if !finish && !h.takes_over() {
            let (left, rest) = std::mem::take(&mut c.queued).into_iter().partition(|m| m.from == Sender::Dispatcher);
            c.queued = rest;
            let left: Vec<Msg> = left;
            unread = !left.is_empty();
            left.into_iter().for_each(|m| self.leave_note(h, member, m));
            h.hub().st.lock().unwrap().stopped_unread |= unread;
        }
        let e = interrupted(by, finish, unread);
        self.emit(h, e.subtask(subtask).attempt(n).to(Actor::of(member)));
        self.stop_subagents(h, conn).await;
        Ok(())
    }

    /// Apply one session command while a turn is running.
    // @project-doc docs/interfaces/20261031-acp_integration.md#turns
    pub(crate) async fn steer_turn<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        c: &mut Control,
        cmd: Steer,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        let (member, subtask, n) = (ctx.member, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        match cmd {
            Steer::Message(m) => {
                let m = c.owed_in(m);
                // Mid-turn steering joins the running turn; without it, or when the agent turns
                // it down, the message waits for the turn to end. A short timeout: while this
                // waits, the session loop answers nothing else, and the agent may itself be
                // waiting for us (for example on a permission request). Past it the agent may
                // have the message all the same, so it is not sent again.
                // A slash command runs only as a prompt of its own: cut into a turn, the agent
                // would read it as words. It waits for the turn to end like any queued message.
                // What came of dispatched work waits too: it is news to judge, not a word on this turn.
                let offered = c.steering
                    && !c.taken_back
                    && m.from != Sender::Dispatched
                    && !janus_base::text::is_command(&m.text);
                if !self.steer_in(h, conn, sid, offered, &m, ctx).await {
                    self.route_message(h, member, subtask, n, &m.id, Delivery::Queued);
                    c.wait_for_turn(m);
                }
            }
            // Not taken into the turn, a redirect stops it and is the next prompt.
            Steer::Redirect(m) => {
                if !self.steer_in(h, conn, sid, c.steering, &m, ctx).await {
                    self.cut_turn_for(h, conn, sid, c, &m.id, ctx).await?;
                    c.queued.push(m);
                }
            }
            // A new goal: the turn on the old one stops, and the goal is the next prompt. Sent
            // while the person holds the session, it hands the session back first.
            Steer::Goal(m) => {
                if c.held_by_person() {
                    self.hand_back(h, c, ctx, true);
                }
                self.cut_turn_for(h, conn, sid, c, &m.id, ctx).await?;
                c.goal = Some(m);
            }
            Steer::Interrupt(by) => self.stop_turn(h, conn, sid, c, ctx, Stop::Turn(by.as_ref())).await?,
            Steer::Finish => self.stop_turn(h, conn, sid, c, ctx, Stop::Finish).await?,
            // Still waiting for the turn to end, the message just leaves the queue. The agent
            // already has it (it started this turn or was cut into it, or an earlier turn read it):
            // the turn stops, as with Interrupt, and the person's next message says to go by it.
            Steer::Retract(id) => {
                if self.unqueue(h, c, ctx, &id) {
                    return Ok(());
                }
                // Taken back also when its agent is gone and there is no turn to stop.
                let stopped = self.stop_turn(h, conn, sid, c, ctx, Stop::Turn(None)).await;
                self.retracted(h, ctx.member, subtask, n, Taken { id: &id, read: true, stopped: stopped.is_ok() });
                c.taken_back = true;
                c.owed = self.owed_after(h, &id);
                stopped?;
            }
            Steer::Waiting(w) => {
                if let Some(m) = self.take_waiting(h, c, ctx, w) {
                    self.send_now(h, (conn, sid), c, true, m, ctx).await?;
                }
            }
            // In a turn the session is not idle.
            Steer::Park(_) => {}
            Steer::TakeOver => {
                if !c.held_by_person() {
                    self.take_over(h, c, ctx, true);
                }
            }
            Steer::Control(control) => self.apply_control(h, conn, sid, control, ctx).await,
            Steer::StopBackground(id) => self.stop_background(h, conn, sid, &id, ctx).await,
            Steer::HandBack => {
                if c.held_by_person() {
                    self.hand_back(h, c, ctx, false);
                }
            }
        }
        Ok(())
    }

    /// Switch one of the session's controls while it is open: an ACP session mode, or a config
    /// option (the model, the effort, a permission mode). The agent's answer is the new state.
    pub async fn apply_control<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        control: SessionControl,
        ctx: &Ctx<'_>,
    ) {
        if let Err(err) = self.set_control(h, conn, sid, &control, ctx).await {
            let id = &control.id;
            let why = clip(&format!("{err:#}"), 120);
            self.show(
                h,
                (
                    EventKind::SessionControl,
                    format!("切换 {id} 没有成功：{why}"),
                    json!({ "id": id, "failed": true, "error": why }),
                ),
                ctx,
            );
        }
    }

    async fn set_control<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        control: &SessionControl,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        let SessionControl { id, value, via } = control;
        crate::plan_mode::may_switch(h, value)?;
        // The agent would take the switch and go on not asking (`AT_OPENING`).
        let keeps = |m: &Member| m.kind.profile().opening_mode(&m.session).is_some();
        let mode = *via == ControlVia::Mode && id != janus_agents::plan_mode::PLAN_SWITCH;
        if (mode || id == "mode") && h.hub().member(ctx.member).is_some_and(|m| keeps(&m)) {
            bail!("这个会话的权限在打开时已经定下，不能中途切换");
        }
        if *via == ControlVia::Mode {
            conn.request("session/set_mode", json!({ "sessionId": sid, "modeId": value })).await?;
            self.show(
                h,
                (
                    EventKind::SessionControl,
                    zh!("你把模式切换为 {}", value.as_str().unwrap_or_default()),
                    json!({ "id": id, "value": value, "via": via.as_str(), "by": "user" }),
                ),
                ctx,
            );
        } else {
            let r = conn
                .request("session/set_config_option", json!({ "sessionId": sid, "configId": id, "value": value }))
                .await?;
            self.show(
                h,
                (
                    EventKind::SessionControl,
                    zh!("你把 {id} 切换为 {}", value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())),
                    json!({ "id": id, "value": value, "via": via.as_str(), "by": "user" }),
                ),
                ctx,
            );
            if r["configOptions"].is_array() {
                let mut options = janus_agents::session_options::session_options(&r);
                crate::turn::add_members_mode(h, ctx, &mut options);
                self.show(h, (EventKind::SessionControls, "会话选项已更新".into(), options), ctx);
            }
        }
        Ok(())
    }
}

/// What became of a message steered into the running turn (`steer_into_turn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Steered {
    /// The agent took it into the turn.
    Injected,
    /// The agent has no turn to take it into: it is to be a prompt of its own.
    Idle,
    /// The agent failed on it, or it was not offered (no steering, a slash command): it waits
    /// for the turn to end.
    Refused,
    /// No answer in time, or the connection went: the agent may have it.
    Unsure,
}
