//! Requests an agent sends the client mid-turn (a permission request, an elicitation): put to
//! whoever decides them and answered in the request's own terms.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::turn::*;
use crate::*;
use anyhow::{Result, bail};
use janus_agents::kinds::PlanReview;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::delivery::Delivery;
use janus_model::session::permission::PermissionKind;
use serde_json::{Value, json};

impl Sessions {
    /// Put an agent's request to whoever decides it and answer it in the request's own terms:
    /// a permission request with the option they pick (every option the agent offered, not just
    /// allow/deny), an elicitation with the form they fill in or the link they finish. What an
    /// agent may do without asking is its permission mode, chosen on the employee; whatever it does
    /// ask lands here. An approval goes first to whoever handed out the work
    /// (`Holder::approval_goes_to`), a form to the person alone. While waiting, the session stays responsive: an interrupt or finish
    /// withdraws the request, an abort or the agent's exit ends the attempt, and messages queue for the
    /// end of the turn.
    pub(crate) async fn user_request<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        request: AgentRequest<'_>,
        ctx: &Ctx<'_>,
        mut ctl: Option<&mut Control>,
    ) -> Result<Value> {
        let AgentRequest { method, plan, .. } = request;
        let params = request.as_permission();
        let subtask = ctx.subtask.unwrap_or_default();
        let n = ctx.attempt.unwrap_or(0);
        let elicit = method == "elicitation/create";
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
        let selected = |id: &str| json!({ "outcome": { "outcome": "selected", "optionId": id } });
        if !elicit
            && super::calls::janus_own(tool)
            && let Some(once) = pick(|k| k == PermissionKind::AllowOnce)
        {
            return Ok(selected(&once));
        }

        let key = format!("req-{}-{}-{}", if subtask.is_empty() { ctx.member } else { subtask }, n, now_ms());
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
            if let Some(plan) = plan {
                crate::plan_mode::put_plan(&mut data, plan);
            }
            ev(EventKind::ApprovalRequested, Actor::of(ctx.member), format!("请求批准：{}", clip(&title, 50)))
                .data(data)
        };
        if !subtask.is_empty() {
            e = e.subtask(subtask).attempt(n);
        }
        let wait = self.wait_for(h, &key, ctx.owner(), if plan.is_some() { Ask::Plan } else { Ask::Request })?;
        self.emit(h, e);
        if let Some(first) = &first {
            h.approval_put(&key, first);
        }
        let _held = h.hub().held(&ctx.session(), n);
        tokio::pin!(wait);
        loop {
            let steer = next_steer(&mut ctl);
            tokio::select! {
                // An answer already given is not withdrawn.
                biased;
                decision = &mut wait => {
                    return Ok(match (decision?, elicit) {
                        (Decision::Approval { allow, option, said }, _) if let Some(plan) = plan => {
                            self.plan_answered(h, ctl, ctx, plan, (allow, option.as_deref()), said)
                        }
                        (Decision::Input { action: InputAction::Accept, content }, true) => {
                            json!({ "action": "accept", "content": content })
                        }
                        (Decision::Input { action: InputAction::Decline, .. }, true) => json!({ "action": "decline" }),
                        (_, true) => json!({ "action": "cancel" }),
                        (Decision::Approval { option: Some(o), .. }, false)
                            if options.iter().any(|x| x["optionId"] == o.as_str()) =>
                        {
                            selected(&o)
                        }
                        (Decision::Approval { allow: true, .. }, false) => selected(&allow),
                        (_, false) => match &reject {
                            Some(r) => selected(r),
                            None => json!({ "outcome": { "outcome": "cancelled" } }),
                        },
                    });
                }
                () = conn.closed() => {
                    self.withdraw(h, &key, subtask, n, "Agent 已退出，没有人再等这个回答，撤回这个请求");
                    bail!("Agent 进程意外退出");
                }
                cmd = steer => {
                    let Some(c) = ctl.as_mut() else { continue };
                    match cmd {
                        None => {
                            self.withdraw(h, &key, subtask, n, "会话已结束，撤回这个请求");
                            return Err(Cancelled.into());
                        }
                        // A message still queued behind this request just leaves the queue.
                        Some(Steer::Retract(id)) if self.unqueue(h, c, ctx, &id) => {}
                        Some(cmd @ (Steer::Interrupt(_) | Steer::Finish | Steer::Goal(_) | Steer::Retract(_))) => {
                            self.withdraw(h, &key, subtask, n, "这一轮被打断，撤回这个请求");
                            self.steer_turn(h, conn, sid, c, cmd, ctx).await?;
                            return Ok(request.cancelled());
                        }
                        Some(Steer::Message(m) | Steer::Redirect(m)) => {
                            // The agent is blocked on this request; the message goes in after the turn.
                            self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Queued);
                            c.wait_for_turn(m);
                        }
                        Some(cmd) => self.steer_turn(h, conn, sid, c, cmd, ctx).await?,
                    }
                }
            }
        }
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
pub(crate) struct AgentRequest<'a> {
    pub method: &'a str,
    pub params: &'a Value,
    /// The plan it hands over, when it does.
    pub plan: Option<&'a PlanReview>,
}

impl AgentRequest<'_> {
    /// It as ACP's permission request, which one that hands a plan over its own way is read as.
    fn as_permission(&self) -> &Value {
        self.plan.map_or(self.params, |p| &p.params)
    }

    /// The reply when nobody answers it any more.
    fn cancelled(&self) -> Value {
        let reply = self.plan.and_then(|p| p.reply);
        reply.map_or_else(|| cancelled_reply(self.method), |reply| reply(None, ""))
    }
}

/// Whether an agent's request is for someone to decide: an approval or a form.
pub fn is_user_request(method: &str) -> bool {
    matches!(method, "session/request_permission" | "elicitation/create")
}

/// The reply to an agent request Janus cannot put in front of anyone: a session that is closing,
/// or an agent check.
pub fn cancelled_reply(method: &str) -> Value {
    match method {
        "elicitation/create" => json!({ "action": "cancel" }),
        _ => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}
