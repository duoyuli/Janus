//! A chat in its agent's plan mode: what the mode it was switched to leaves for its next session, and the
//! person's word on the plan the agent hands over (`PlanReview`), which ends the wait for it.

use crate::Sessions;
use crate::action::session::decided_by;
use crate::action::{SessionAction, SessionTarget};
use crate::messages::ReadWith;
use crate::*;
use anyhow::{Result, bail};
use janus_agents::kinds::PlanReview;
use janus_agents::plan_mode::switched;
use janus_agents::session_options::{is_plan_value, session_label};
use janus_kernel::records::RecordsDb;
use janus_model::json::list;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::delivery::Delivery;
use janus_model::session::permission::PermissionKind;
use janus_model::session::plan_answer::PlanAnswer;
use serde_json::{Value, json};
use std::sync::Arc;

/// Refuses to switch a session of `h` to `value` when that is a plan mode and it is not one of a chat.
pub(crate) fn may_switch<H: Holder + ?Sized>(h: &H, value: &Value) -> Result<()> {
    if is_plan_value(value) && !h.plans() {
        bail!("计划模式只在对话里用");
    }
    Ok(())
}

/// Puts `plan` in the data of the approval it is asked with, which says it once: not in its call's input too.
pub(crate) fn put_plan(data: &mut Value, plan: &PlanReview) {
    data["plan"] = json!({ "text": plan.text, "said": plan.said });
    (data["rawInput"], data["command"]) = (Value::Null, json!(""));
}

/// Refuses an answer the plan's `options` do not have. What the agent goes on in is theirs to say: an approval that
/// names none of several is asked which, never given the first.
fn offered(options: &[Value], allow: bool, option: Option<&str>) -> Result<()> {
    let fits = |o: &&Value| PermissionKind::of(o).is_some_and(|k| k.allows() == allow);
    match option {
        Some(id) if options.iter().filter(fits).any(|o| o["optionId"] == id) => Ok(()),
        Some(id) => bail!("这份计划没有这个选项：{id}"),
        None if allow && options.iter().filter(fits).count() > 1 => bail!("这份计划有几种同意方式，要写明选哪一种"),
        None => Ok(()),
    }
}

impl Sessions {
    /// Event `kind` with `data` is about to go on the record of `ctx`'s session: what it switches a chat to is
    /// what its next session opens in (`Member::session`), and the Agent it may move to takes over. Before
    /// `follow_mode`, which says what it ran in until now.
    pub(crate) fn keep_mode<H: Holder + ?Sized>(&self, h: &H, kind: EventKind, data: &Value, ctx: &Ctx<'_>) {
        if !matches!(kind, EventKind::SessionControl | EventKind::SessionControls) || !h.plans() {
            return;
        }
        let now = |h: &H| h.hub().st.lock().unwrap().sessions.get(&ctx.session())?.mode.value().map(str::to_owned);
        // Nothing said yet: these are the options it opens with.
        let (Some(mode), Some(m)) = (now(h), h.hub().member(ctx.member)) else { return };
        let Some(session) = switched(&m.session, m.kind, kind, data, &mode) else { return };
        let _one_at_a_time = self.changing_members();
        let Some(m) = h.hub().member(ctx.member) else { return };
        let label = self.agents.agent(&m.agent).map(|a| session_label(&session, a.controls()));
        let changed = Member {
            began: m.began.clone().or_else(|| Some(m.session.clone())),
            permission: label.unwrap_or_else(|_| m.permission.clone()),
            session,
            ..(*m).clone()
        };
        janus_base::config::logged(self.store_member(h, changed), "keeping the mode a chat was switched to");
    }

    /// Member `m` of `h` is as it is here from now on, in memory and in its record's snapshot.
    fn store_member<H: Holder + ?Sized>(&self, h: &H, m: Member) -> Result<()> {
        let (id, owner) = (&h.hub().id, h.hub().log.owner());
        if let Some(row) = self.k.db.record(id)? {
            let kept = crate::quota::with_members(&row.snapshot, std::slice::from_ref(&m));
            self.k.db.set_snapshot(id, owner, &kept)?;
        }
        let m = Arc::new(m);
        let members = h.hub().everyone().into_iter();
        h.hub().set_members(members.map(|was| if was.id == m.id { m.clone() } else { was }).collect());
        Ok(())
    }

    /// The options of the plan `key` waits for a word on, when it is one.
    pub(crate) fn plan_options<H: Holder + ?Sized>(&self, h: &H, key: &str) -> Option<Arc<[Value]>> {
        match &h.hub().st.lock().unwrap().pending.get(key)?.ask {
            Ask::Plan(options) => Some(options.clone()),
            _ => None,
        }
    }

    /// Someone's word on a plan with `options` (`SessionAction::Approve`). What they want changed is a message of theirs that
    /// goes to the agent with the answer: sent apart it would reach the turn the answer ends.
    pub(crate) fn decide_plan<H: Holder + ?Sized>(
        &self,
        h: &H,
        options: &[Value],
        action: &SessionAction,
        assignee: &str,
    ) -> Result<()> {
        let SessionAction::Approve { key, subtask, member, allow, option, label, note, decided } = action else {
            bail!("不是对计划的答复")
        };
        offered(options, *allow, option.as_deref())?;
        let to = decided_by(assignee, member);
        let words = if note.trim().is_empty() { decided.more.trim() } else { note.trim() };
        let mut data = json!({ "key": key, "option": option, "label": label });
        decided.by.mark(&mut data);
        if !words.is_empty() {
            data["note"] = json!(words);
        }
        let (kind, text) = match (allow, words.is_empty()) {
            (true, _) => (EventKind::ApprovalGranted, "同意了计划"),
            (false, false) => (EventKind::ApprovalDenied, "要它改计划"),
            (false, true) => (EventKind::ApprovalDenied, "没有同意计划"),
        };
        let said = (!words.is_empty()).then(|| match decided.by.agent() {
            true => self.said_deciding(h, decided, subtask, to),
            false => {
                let with = ReadWith { taken: None, questions: &[], by: decided.by, passed: None, comments: None };
                self.post_from_person(h, to, subtask, words, &[], with)
            }
        });
        let words_kept = said.clone();
        // Approved with a word more, it goes into the turn that goes on.
        let (with, after) = if *allow { (None, said) } else { (said, None) };
        let decision = Decision::Approval { allow: *allow, option: option.clone(), said: with };
        let e = ev(kind, decided.by.actor(), text).data(data);
        if let Err(err) = self.decide(h, key, subtask, to, e, decision) {
            // Answered or withdrawn in that moment: what was said is on record by now, and goes in with what comes next.
            if let Some(m) = words_kept {
                self.leave_note(h, to, m);
            }
            return Err(err);
        }
        let Some(m) = after else { return Ok(()) };
        let to = SessionTarget { member: to.into(), subtask: subtask.clone() };
        self.send_steer(h, to.send_to(), Steer::Message(m))
    }

    /// What goes back to the agent for the answer `allow` with `option` to its `plan`, and where what was said
    /// with it goes: into the answer when the agent takes it there, else first thing after the turn, which a
    /// plan turned down ends.
    pub(crate) fn plan_answered<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctl: Option<&mut Control>,
        ctx: &Ctx<'_>,
        plan: &PlanReview,
        (allow, option): (bool, Option<&str>),
        said: Option<Msg>,
    ) -> Value {
        let options = list(&plan.params["options"]);
        let named = options.iter().find(|o| option.is_some_and(|id| o["optionId"] == id));
        let fits = |o: &&Value| PermissionKind::of(o).is_some_and(|k| k.allows() == allow);
        let picked = named.or_else(|| options.iter().find(fits));
        let words = said.as_ref().map(|m| m.text.clone()).unwrap_or_default();
        if let Some(m) = said {
            let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
            if plan.reply.is_some() {
                self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Steer);
                self.delivered_steer(h, ctx, &m.id);
            } else if let Some(c) = ctl {
                self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Queued);
                c.wait_for_turn(m);
            } else {
                self.leave_note(h, ctx.member, m);
            }
        }
        if let Some(reply) = plan.reply {
            return reply(picked.and_then(PlanAnswer::of), &words);
        }
        match picked {
            Some(o) => json!({ "outcome": { "outcome": "selected", "optionId": o["optionId"] } }),
            None => crate::requests::cancelled_reply("session/request_permission"),
        }
    }
}
