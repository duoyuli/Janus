//! Requests an agent sends the client mid-turn (a permission request, an elicitation): put to
//! whoever decides them and answered in the request's own terms.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::acp::client::RequestId;
use crate::turn::*;
use crate::watch::Held;
use crate::*;
use anyhow::Result;
use janus_agents::kinds::PlanReview;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::delivery::Delivery;
use janus_model::session::permission::PermissionKind;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

/// A request put to whoever decides it, which the agent waits on.
pub(crate) struct Requested<'h> {
    id: RequestId,
    key: String,
    method: String,
    options: Vec<Value>,
    allow: String,
    reject: Option<String>,
    decision: Awaited,
    /// The plan it hands over, when it does.
    plan: Option<PlanReview>,
    /// The watchdog leaves the session alone meanwhile.
    _held: Held<'h>,
    /// The subagent that asks, which waits meanwhile.
    _asks: Option<crate::subagents::Asks>,
}

impl Requested<'_> {
    /// The reply when nobody answers it any more.
    fn withdrawn(&self) -> Value {
        let reply = self.plan.as_ref().and_then(|p| p.reply);
        reply.map_or_else(|| cancelled_reply(&self.method), |reply| reply(None, ""))
    }

    /// `decision` in the request's own terms.
    fn reply(&self, decision: Decision) -> Value {
        match (decision, self.method == ELICITATION) {
            (Decision::Input { action: InputAction::Accept, content }, true) => {
                json!({ "action": "accept", "content": content })
            }
            (Decision::Input { action: InputAction::Decline, .. }, true) => json!({ "action": "decline" }),
            (_, true) => json!({ "action": "cancel" }),
            (Decision::Approval { option: Some(o), .. }, false)
                if self.options.iter().any(|x| x["optionId"] == o.as_str()) =>
            {
                selected(&o)
            }
            (Decision::Approval { allow: true, .. }, false) => selected(&self.allow),
            (_, false) => match &self.reject {
                Some(r) => selected(r),
                None => cancelled_reply(&self.method),
            },
        }
    }
}

/// What a turn's agent asked and waits for, in the order it asked. An agent may ask several things at once (Codex,
/// Antigravity), and goes on with the rest of its work meanwhile.
#[derive(Default)]
pub(crate) struct Requests<'h> {
    out: Vec<Requested<'h>>,
    /// One was refused this turn. An agent may end its turn on that, as Codex does, to hear what to do instead.
    pub refused: bool,
}

impl<'h> Requests<'h> {
    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// The next of them to be answered, whichever it is, with the answer (`Sessions::reply_to`); never, while none is out.
    pub async fn answered(&mut self) -> Result<(Requested<'h>, Decision)> {
        let (at, decision) = std::future::poll_fn(|cx| {
            let ready = self.out.iter_mut().enumerate().find_map(|(at, r)| match Pin::new(&mut r.decision).poll(cx) {
                Poll::Ready(decision) => Some((at, decision)),
                Poll::Pending => None,
            });
            ready.map_or(Poll::Pending, Poll::Ready)
        })
        .await;
        let r = self.out.remove(at);
        let decision = decision?;
        self.refused |= matches!(decision, Decision::Approval { allow: false, .. });
        Ok((r, decision))
    }
}

fn selected(id: &str) -> Value {
    json!({ "outcome": { "outcome": "selected", "optionId": id } })
}

impl Sessions {
    /// The reply to request `r` for `decision`, and the id it goes to.
    pub(crate) fn reply_to<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctl: Option<&mut Control>,
        ctx: &Ctx<'_>,
        r: Requested<'_>,
        decision: Decision,
    ) -> (RequestId, Value) {
        let reply = match (&r.plan, decision) {
            (Some(plan), Decision::Approval { allow, option, said }) => {
                self.plan_answered(h, ctl, ctx, plan, (allow, option.as_deref()), said)
            }
            (_, decision) => r.reply(decision),
        };
        (r.id, reply)
    }

    /// Put an agent's request to whoever decides it, to be answered in the request's own terms:
    /// a permission request with the option they pick (every option the agent offered, not just
    /// allow/deny), an elicitation with the form they fill in or the link they finish. What an
    /// agent may do without asking is its permission mode, chosen on the employee; whatever it does
    /// ask lands here. An approval goes first to whoever handed out the work
    /// (`Holder::approval_goes_to`), a form to the person alone. The turn goes on while `out` waits:
    /// what the agent says and does beside it shows as it comes.
    pub(crate) async fn user_request<'h, H: Holder + ?Sized>(
        &self,
        h: &'h H,
        (conn, sid): (&AcpConn, &str),
        request: AgentRequest,
        ctx: &Ctx<'_>,
        out: &mut Requests<'h>,
    ) -> Result<()> {
        let AgentRequest { id, method, params: sent, plan } = request;
        let params = plan.as_ref().map_or(&sent, |p| &p.params);
        let subtask = ctx.subtask.unwrap_or_default();
        let n = ctx.attempt.unwrap_or(0);
        let elicit = method == ELICITATION;
        let options = params["options"].as_array().cloned().unwrap_or_default();
        let pick = |fits: fn(PermissionKind) -> bool| {
            options
                .iter()
                .find(|o| PermissionKind::of(o).is_some_and(fits))
                .and_then(|o| o["optionId"].as_str())
                .map(str::to_owned)
        };
        let allow = pick(|k| k == PermissionKind::AllowOnce)
            .or_else(|| pick(PermissionKind::allows))
            .or_else(|| options.first().and_then(|o| o["optionId"].as_str().map(str::to_owned)))
            .unwrap_or_default();
        // An agent that offers no way to refuse is told the request was cancelled: a rejection
        // never goes back as one of its allow options.
        let reject = pick(|k| !k.allows());
        let tool = &params["toolCall"];
        let title = if elicit {
            params["message"].as_str().unwrap_or("Agent 需要你填写信息").to_string()
        } else {
            tool["title"].as_str().unwrap_or("执行操作").to_string()
        };
        let command = summarize_input(&tool["rawInput"], &title);
        if !elicit
            && super::calls::asks_for_own(tool, &super::calls::Caller::new(conn.kind, &h.hub().id))
            && let Some(once) = pick(|k| k == PermissionKind::AllowOnce)
        {
            return conn.respond(id, selected(&once)).await;
        }

        // Two asked in the same millisecond are two requests.
        let named = |at: i64| format!("req-{}-{n}-{at}", if subtask.is_empty() { ctx.member } else { subtask });
        let key = {
            let st = h.hub().st.lock().unwrap();
            let free = (now_ms()..).map(named).find(|key| !st.pending.contains_key(key));
            free.expect("some millisecond is free")
        };
        let mode = params["mode"].as_str().unwrap_or("form");
        let first = if elicit { None } else { h.approval_goes_to(ctx) };
        let mut e = if elicit {
            ev(EventKind::InputRequested, Actor::of(ctx.member), format!("请你填写：{}", clip(&title, 50))).data(
                json!({
                    "key": key, "member": ctx.member, "mode": mode, "message": title,
                    "schema": params["requestedSchema"], "url": params["url"],
                    "toolCallId": params["toolCallId"], "meta": params["_meta"],
                }),
            )
        } else {
            // The call it asks about (`toolCallId`), so the conversation marks that call; `meta`
            // carries what the agent says of the request itself (AIR's title and default answer).
            let mut data = json!({
                "key": key, "member": ctx.member, "command": command, "title": title,
                "toolCallId": tool["toolCallId"], "toolKind": tool["kind"], "content": tool["content"],
                "rawInput": tool["rawInput"], "options": options, "meta": params["_meta"],
            });
            if let Some(first) = &first {
                data["firstAsked"] = json!(first);
            }
            if let Some(plan) = &plan {
                crate::plan_mode::put_plan(&mut data, plan);
            }
            ev(EventKind::ApprovalRequested, Actor::of(ctx.member), format!("请求批准：{}", clip(&title, 50)))
                .data(data)
        };
        if !subtask.is_empty() {
            e = e.subtask(subtask).attempt(n);
        }
        let (who, asks) = self.subagent_asks(h, conn, sid, &sent).unzip();
        if let Some(who) = who {
            e = e.also(json!({ "subagent": who }));
        }
        let ask = if plan.is_some() { Ask::Plan(options.clone().into()) } else { Ask::Request };
        let decision = self.wait_for(h, &key, ctx.owner(), ask)?;
        self.emit(h, e);
        if let Some(first) = &first {
            h.approval_put(&key, first);
        }
        let _held = h.hub().held(&ctx.session(), n);
        out.out.push(Requested { id, key, method, options, allow, reject, decision, plan, _held, _asks: asks });
        Ok(())
    }

    /// The person's command while the agent waits for an answer in `out`. What ends the turn withdraws the
    /// requests; a message waits for the end of the turn, since the agent is blocked.
    pub(crate) async fn steer_while_asking<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: (&AcpConn, &str),
        out: &mut Requests<'_>,
        c: &mut Control,
        cmd: Steer,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        let (conn, sid) = session;
        match cmd {
            // A message still queued behind the requests just leaves the queue.
            Steer::Retract(id) if self.unqueue(h, c, ctx, &id) => {}
            // Sent now, it goes in ahead of the requests, which the agent would wait on: the turn stops.
            Steer::Waiting(w) => {
                let Some(m) = self.take_waiting(h, c, ctx, w) else { return Ok(()) };
                let gone = self.withdraw_all(h, out, ctx, "这一轮被打断，撤回这个请求");
                self.send_now(h, session, c, false, m, ctx).await?;
                for r in gone {
                    let reply = r.withdrawn();
                    conn.respond(r.id, reply).await?;
                }
            }
            cmd @ (Steer::Interrupt(_) | Steer::Finish | Steer::Goal(_) | Steer::Retract(_)) => {
                let gone = self.withdraw_all(h, out, ctx, "这一轮被打断，撤回这个请求");
                self.steer_turn(h, conn, sid, c, cmd, ctx).await?;
                for r in gone {
                    let reply = r.withdrawn();
                    conn.respond(r.id, reply).await?;
                }
            }
            Steer::Message(m) | Steer::Redirect(m) => {
                let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
                self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Queued);
                c.wait_for_turn(m);
            }
            cmd => self.steer_turn(h, conn, sid, c, cmd, ctx).await?,
        }
        Ok(())
    }

    /// The turn is over, as `ended` says, with requests still in `out`: nobody waits for their answers any more.
    /// One decided as it ended is still told so: what asked may go on without the turn (a subagent).
    pub(crate) async fn requests_over<H: Holder + ?Sized, T>(
        &self,
        h: &H,
        conn: &AcpConn,
        out: &mut Requests<'_>,
        mut ctl: Option<&mut Control>,
        ctx: &Ctx<'_>,
        ended: &Result<T>,
    ) {
        if out.is_empty() {
            return;
        }
        let exited = tokio::select! {
            biased;
            () = conn.closed() => true,
            () = std::future::ready(()) => false,
        };
        let text = match ended {
            Err(e) if e.is::<Cancelled>() => "会话已结束，撤回这个请求",
            _ if exited => "Agent 已退出，没有人再等这个回答，撤回这个请求",
            _ => "这一轮已结束，没有人再等这个回答，撤回这个请求",
        };
        for r in self.withdraw_all(h, out, ctx, text) {
            let reply = r.withdrawn();
            let _ = conn.respond(r.id, reply).await;
        }
        while !out.is_empty() {
            if let Ok((r, decision)) = out.answered().await {
                let (id, reply) = self.reply_to(h, ctl.as_deref_mut(), ctx, r, decision);
                let _ = conn.respond(id, reply).await;
            }
        }
    }

    /// Withdraw the requests in `out` that are not answered yet, and tell the app to remove their cards. One
    /// answered already is on record as such, and its answer is on its way.
    fn withdraw_all<'h, H: Holder + ?Sized>(
        &self,
        h: &H,
        out: &mut Requests<'h>,
        ctx: &Ctx<'_>,
        text: &str,
    ) -> Vec<Requested<'h>> {
        let mut gone = vec![];
        for r in std::mem::take(&mut out.out) {
            if !h.hub().st.lock().unwrap().pending.contains_key(&r.key) {
                out.out.push(r);
                continue;
            }
            self.withdraw(h, &r.key, ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0), text);
            gone.push(r);
        }
        gone
    }

    /// Drop a pending decision nobody can act on any more, and tell the app to remove its card.
    pub fn withdraw<H: Holder + ?Sized>(&self, h: &H, key: &str, subtask: &str, n: i64, text: &str) {
        h.hub().st.lock().unwrap().pending.remove(key);
        let mut e = ev(EventKind::DecisionWithdrawn, Actor::Janus, text).data(json!({ "key": key }));
        if !subtask.is_empty() {
            e = e.subtask(subtask).attempt(n);
        }
        self.emit(h, e);
    }
}

/// A request the agent sent the client mid-turn: a permission request or an elicitation.
pub(crate) struct AgentRequest {
    pub id: RequestId,
    pub method: String,
    pub params: Value,
    /// The plan it hands over, when it does: read as ACP's permission request then (`PlanReview::params`).
    pub plan: Option<PlanReview>,
}

const ELICITATION: &str = "elicitation/create";

/// Whether an agent's request is for someone to decide: an approval or a form.
pub fn is_user_request(method: &str) -> bool {
    matches!(method, "session/request_permission" | ELICITATION)
}

/// The reply to an agent request Janus cannot put in front of anyone: a session that is closing,
/// or an agent check.
pub fn cancelled_reply(method: &str) -> Value {
    match method {
        ELICITATION => json!({ "action": "cancel" }),
        _ => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}
