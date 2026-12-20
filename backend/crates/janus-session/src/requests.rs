//! Requests an agent sends the client mid-turn (a permission request, an elicitation): put in
//! front of the person and answered in the request's own terms.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::turn::*;
use crate::*;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::delivery::Delivery;
use serde_json::{Value, json};

impl Sessions {
    /// Put an agent's request in front of the person and answer it in the request's own terms:
    /// a permission request with the option they pick (every option the agent offered, not just
    /// allow/deny), an elicitation with the form they fill in or the link they finish. What an
    /// agent may do without asking is its permission mode, chosen on the employee; whatever it does
    /// ask lands here. While waiting, the session stays responsive: an interrupt or finish
    /// withdraws the request, an abort ends the attempt, and messages queue for the end of the turn.
    // @project-doc docs/interfaces/20261031-acp_integration.md#user_request_replies
    pub(crate) async fn user_request<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        request: AgentRequest<'_>,
        ctx: &Ctx<'_>,
        mut ctl: Option<&mut Control>,
    ) -> Result<Value> {
        let AgentRequest { method, params } = request;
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
            ev(EventKind::ApprovalRequested, Actor::of(ctx.member), format!("请求批准：{}", clip(&title, 50))).data(
                json!({
                    "key": key, "member": ctx.member, "command": command, "title": title,
                    "toolCallId": tool["toolCallId"], "toolKind": tool["kind"], "content": tool["content"],
                    "rawInput": tool["rawInput"], "options": options, "meta": params["_meta"],
                }),
            )
        };
        if !subtask.is_empty() {
            e = e.subtask(subtask).attempt(n);
        }
        let wait = self.wait_for(h, &key, ctx.owner(), Ask::Request)?;
        self.emit(h, e);
        let _held = h.hub().held(&ctx.session(), n);
        tokio::pin!(wait);
        loop {
            let steer = next_steer(&mut ctl);
            tokio::select! {
                decision = &mut wait => {
                    return Ok(match (decision?, elicit) {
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
                cmd = steer => {
                    let Some(c) = ctl.as_mut() else { continue };
                    match cmd {
                        None => {
                            self.withdraw(h, &key, subtask, n, "会话已结束，撤回这个请求");
                            return Err(Cancelled.into());
                        }
                        // A message still queued behind this request just leaves the queue.
                        Some(Steer::Retract(id)) if self.unqueue(h, c, ctx, &id) => {}
                        Some(cmd @ (Steer::Interrupt | Steer::Finish | Steer::Goal(_) | Steer::Retract(_))) => {
                            self.withdraw(h, &key, subtask, n, "这一轮被打断，撤回这个请求");
                            self.steer_turn(h, conn, sid, c, cmd, ctx).await?;
                            return Ok(cancelled_reply(method));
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
}

/// The reply to an agent request Janus cannot put in front of anyone: a session that is closing,
/// or an agent check.
pub fn is_user_request(method: &str) -> bool {
    matches!(method, "session/request_permission" | "elicitation/create")
}

pub fn cancelled_reply(method: &str) -> Value {
    match method {
        "elicitation/create" => json!({ "action": "cancel" }),
        _ => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

janus_base::wire_enum! {
    /// What an approval option does, as ACP names it (`PermissionOptionKind`).
    pub enum PermissionKind {
        AllowOnce = "allow_once",
        AllowAlways = "allow_always",
        RejectOnce = "reject_once",
        RejectAlways = "reject_always",
    }
}

impl PermissionKind {
    /// The kind of an option as the agent sent it; none for one ACP does not name.
    pub fn of(option: &Value) -> Option<PermissionKind> {
        option["kind"].as_str().and_then(PermissionKind::parse)
    }

    pub fn allows(self) -> bool {
        matches!(self, PermissionKind::AllowOnce | PermissionKind::AllowAlways)
    }
}

impl PermissionKind {
    /// The option in the same words whatever the agent wrote.
    pub fn word(self, l: Lang) -> &'static str {
        match self {
            PermissionKind::AllowOnce => l.pick("允许一次", "Allow Once"),
            PermissionKind::AllowAlways => l.pick("始终允许", "Always Allow"),
            PermissionKind::RejectOnce => l.pick("拒绝", "Deny"),
            PermissionKind::RejectAlways => l.pick("始终拒绝", "Always Deny"),
        }
    }

    /// What the option does past this once: an "always" option's effect on what the agent asks
    /// next; none for the others.
    pub fn always_note(self, l: Lang) -> Option<&'static str> {
        match self {
            PermissionKind::AllowAlways => {
                Some(l.pick("之后同类操作不再询问", "Future operations of this kind will be allowed automatically"))
            }
            PermissionKind::RejectAlways => {
                Some(l.pick("之后同类操作直接拒绝", "Future operations of this kind will be denied automatically"))
            }
            PermissionKind::AllowOnce | PermissionKind::RejectOnce => None,
        }
    }
}
