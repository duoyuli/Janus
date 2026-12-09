//! Requests an agent sends the client mid-turn (a permission request, an elicitation): put in
//! front of the person and answered in the request's own terms.

use super::*;
use crate::run_view::PermissionKind;

impl App {
    /// Put an agent's request in front of the person and answer it in the request's own terms:
    /// a permission request with the option they pick (every option the agent offered, not just
    /// allow/deny), an elicitation with the form they fill in or the link they finish. What an
    /// agent may do without asking is its permission mode, chosen on the role; whatever it does
    /// ask lands here. While waiting, the session stays responsive: an interrupt or finish
    /// withdraws the request, an abort ends the attempt, and messages queue for the end of the turn.
    // @project-doc docs/interfaces/20261031-acp_integration.md#user_request_replies
    pub(super) async fn user_request(
        &self,
        run: &Run,
        conn: &AcpConn,
        sid: &str,
        request: AgentRequest<'_>,
        ctx: &Ctx<'_>,
        mut ctl: Option<&mut Control>,
    ) -> Result<Value> {
        let AgentRequest { method, params } = request;
        let task = ctx.task.unwrap_or_default();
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

        let key = format!("req-{}-{}-{}", if task.is_empty() { ctx.agent } else { task }, n, now_ms());
        let mode = params["mode"].as_str().unwrap_or("form");
        let mut e = if elicit {
            ev(EventKind::InputRequested, ctx.agent, format!("请你填写：{}", clip(&title, 50))).data(json!({
                "key": key, "agent": ctx.agent, "mode": mode, "message": title,
                "schema": params["requestedSchema"], "url": params["url"],
                "toolCallId": params["toolCallId"], "meta": params["_meta"],
            }))
        } else {
            // The call it asks about (`toolCallId`), so the conversation marks that call; `meta`
            // carries what the agent says of the request itself (AIR's title and default answer).
            ev(EventKind::ApprovalRequested, ctx.agent, format!("请求批准：{}", clip(&title, 50))).data(json!({
                "key": key, "agent": ctx.agent, "command": command, "title": title,
                "toolCallId": tool["toolCallId"], "toolKind": tool["kind"], "content": tool["content"],
                "rawInput": tool["rawInput"], "options": options, "meta": params["_meta"],
            }))
        };
        if !task.is_empty() {
            e = e.task(task).attempt(n);
        }
        let wait = self.wait_for(run, &key, ctx.owner(), Ask::Request)?;
        self.emit(run, e);
        let _held = run.held(&ctx.session(), n);
        tokio::pin!(wait);
        loop {
            let steer = async {
                match ctl.as_mut() {
                    Some(c) => c.rx.recv().await,
                    None => std::future::pending().await,
                }
            };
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
                            self.withdraw(run, &key, task, n, "会话已结束，撤回这个请求");
                            return Err(Cancelled.into());
                        }
                        // A message still queued behind this request just leaves the queue.
                        Some(Steer::Retract(id)) if self.unqueue(run, c, ctx, &id) => {}
                        Some(cmd @ (Steer::Interrupt | Steer::Finish | Steer::Goal(_) | Steer::Retract(_))) => {
                            self.withdraw(run, &key, task, n, "这一轮被打断，撤回这个请求");
                            self.steer_turn(run, conn, sid, c, cmd, ctx).await?;
                            return Ok(cancelled_reply(method));
                        }
                        Some(Steer::Message(m) | Steer::Redirect(m)) => {
                            // The agent is blocked on this request; the message goes in after the turn.
                            self.route_message(run, ctx.agent, task, n, &m.id, Delivery::Queued);
                            c.queued.push(m);
                        }
                        Some(cmd) => self.steer_turn(run, conn, sid, c, cmd, ctx).await?,
                    }
                }
            }
        }
    }

    /// Drop a pending decision nobody can act on any more, and tell the app to remove its card.
    pub(super) fn withdraw(&self, run: &Run, key: &str, task: &str, n: i64, text: &str) {
        run.st.lock().unwrap().pending.remove(key);
        let mut e = ev(EventKind::DecisionWithdrawn, "janus", text).data(json!({ "key": key }));
        if !task.is_empty() {
            e = e.task(task).attempt(n);
        }
        self.emit(run, e);
    }
}

/// A request the agent sent the client mid-turn: a permission request or an elicitation.
pub(super) struct AgentRequest<'a> {
    pub(super) method: &'a str,
    pub(super) params: &'a Value,
}

/// The reply to an agent request Janus cannot put in front of anyone: a session that is closing,
/// or a connection check.
pub(super) fn is_user_request(method: &str) -> bool {
    matches!(method, "session/request_permission" | "elicitation/create")
}

pub fn cancelled_reply(method: &str) -> Value {
    match method {
        "elicitation/create" => json!({ "action": "cancel" }),
        _ => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}
