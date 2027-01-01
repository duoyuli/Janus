//! An agent handing over the plan it made in its plan mode, for the person to approve, have changed or give up.
//! Claude Code and Codex ask as for a permission, Grok in a request of its own; OpenCode and Antigravity ask
//! nothing: their plan is their reply, which the person answers as any other.

use janus_model::session::permission::PermissionKind;
use janus_model::session::plan_answer::PlanAnswer;
use serde_json::{Value, json};

/// A plan an agent hands over, as Janus puts it to the person.
pub struct PlanReview {
    /// The request as ACP's `session/request_permission` has it, each of its options saying which answer it is
    /// (`PlanAnswer::of`).
    pub params: Value,
    /// The plan whole, in Markdown.
    pub text: String,
    /// Its agent says the plan in its reply too, which the conversation shows already.
    pub said: bool,
    /// How the agent takes the answer, with what the person said of the plan, where not as a permission's: one
    /// that takes their words with it. None of the answers: the request is withdrawn.
    pub reply: Option<fn(Option<PlanAnswer>, &str) -> Value>,
}

/// The plan `params` of a permission request hands over in its call's input, as both Claude Code and Codex do;
/// `answers` says what an option does where its kind alone does not.
fn in_permission(
    method: &str,
    params: &Value,
    said: bool,
    answers: fn(&str) -> Option<PlanAnswer>,
) -> Option<PlanReview> {
    let text = params["toolCall"]["rawInput"]["plan"].as_str().filter(|t| !t.trim().is_empty())?;
    if method != "session/request_permission" {
        return None;
    }
    let (text, mut params) = (text.to_string(), params.clone());
    for o in params["options"].as_array_mut().into_iter().flatten() {
        let by_kind = PermissionKind::of(o).map(PlanAnswer::by_kind);
        if let Some(answer) = o["optionId"].as_str().and_then(answers).or(by_kind) {
            o["plan"] = json!(answer);
        }
    }
    Some(PlanReview { params, text, said, reply: None })
}

/// Claude Code's `ExitPlanMode`: each way to approve names the permission mode it goes on in. Kept planning
/// (`reject`), it ends its turn.
pub(super) fn claude(method: &str, params: &Value) -> Option<PlanReview> {
    in_permission(method, params, false, |id| {
        Some(match id {
            "exit-plan-default" => PlanAnswer::ApproveAsking,
            "exit-plan-acceptEdits" => PlanAnswer::ApproveEdits,
            "exit-plan-auto" => PlanAnswer::ApproveAuto,
            "exit-plan-bypass" => PlanAnswer::ApproveAll,
            _ => return None,
        })
    })
}

/// Codex's plan review: approved, it goes on in the permission mode it has. It has said the plan already.
pub(super) fn codex(method: &str, params: &Value) -> Option<PlanReview> {
    in_permission(method, params, true, |_| None)
}

/// Grok's `exit_plan_mode`, which takes what the person says of the plan with its answer.
pub(super) fn grok(method: &str, params: &Value) -> Option<PlanReview> {
    if method != "_x.ai/exit_plan_mode" {
        return None;
    }
    let text = params["planContent"].as_str().unwrap_or_default().to_string();
    let option = |answer: PlanAnswer, kind: PermissionKind, name: &str| json!({ "optionId": answer, "name": name, "kind": kind, "plan": answer });
    let params = json!({
        "toolCall": { "toolCallId": params["toolCallId"], "title": "Exit plan mode", "kind": "switch_mode" },
        "options": [
            option(PlanAnswer::Approve, PermissionKind::AllowOnce, "Approve"),
            option(PlanAnswer::Revise, PermissionKind::RejectOnce, "Request changes"),
            option(PlanAnswer::Drop, PermissionKind::RejectOnce, "Quit plan mode"),
        ],
    });
    Some(PlanReview { params, text, said: false, reply: Some(grok_reply) })
}

fn grok_reply(answer: Option<PlanAnswer>, words: &str) -> Value {
    let outcome = match answer {
        Some(PlanAnswer::Drop) => "abandoned",
        // With nothing said it asks what to change.
        Some(PlanAnswer::Revise) | None => "cancelled",
        Some(_) => "approved",
    };
    if words.is_empty() { json!({ "outcome": outcome }) } else { json!({ "outcome": outcome, "feedback": words }) }
}

#[cfg(test)]
mod tests {
    use crate::kinds::AgentKind;
    use janus_base::lang::Lang;
    use janus_model::session::permission::{PermissionOption, offered};
    use janus_model::session::plan_answer::PlanAnswer as A;
    use serde_json::{Value, json};

    fn options(params: &Value) -> Vec<PermissionOption> {
        offered(&params["options"], Lang::Zh)
    }

    /// As the official runtimes send it (claude-agent-acp 0.120, codex-acp 2.18).
    #[test]
    fn a_plan_is_read_from_the_request_that_hands_it_over() {
        let ask = json!({ "toolCall": { "toolCallId": "t", "title": "Approve Plan", "rawInput": { "plan": "# 计划\n\n1. 改" } },
            "options": [
                { "optionId": "exit-plan-auto", "name": "Yes, and use auto mode", "kind": "allow_always" },
                { "optionId": "exit-plan-default", "name": "Yes, manually approve edits", "kind": "allow_once" },
                { "optionId": "exit-plan-new", "name": "Yes, somehow", "kind": "allow_once" },
                { "optionId": "reject", "name": "No, keep planning", "kind": "reject_once" },
            ] });
        let review = |k: AgentKind, method: &str, p: &Value| k.profile().plan_review.and_then(|read| read(method, p));
        let claude = review(AgentKind::Claude, "session/request_permission", &ask).unwrap();
        assert_eq!((claude.text.as_str(), claude.said), ("# 计划\n\n1. 改", false));
        let plans: Vec<_> = options(&claude.params).iter().map(|o| o.plan).collect();
        assert_eq!(plans, [Some(A::ApproveAuto), Some(A::ApproveAsking), Some(A::Approve), Some(A::Revise)]);
        let auto = &options(&claude.params)[0];
        assert!(auto.help.contains("Yes, and use auto mode"), "the agent's words stay: {}", auto.help);
        assert!(!auto.help.contains("不再询问"), "approving a plan allows nothing of its kind for good");

        let codex = json!({ "toolCall": { "toolCallId": "plan-review:1", "kind": "switch_mode", "rawInput": { "plan": "p" } },
            "options": [{ "optionId": "implement_plan", "name": "Yes", "kind": "allow_once" }] });
        assert!(review(AgentKind::Codex, "session/request_permission", &codex).unwrap().said, "its reply has it");
        let command = json!({ "toolCall": { "title": "ls", "rawInput": { "command": "ls" } }, "options": [] });
        assert!(review(AgentKind::Claude, "session/request_permission", &command).is_none(), "any other request");
        assert!(review(AgentKind::Claude, "elicitation/create", &ask).is_none());
        for kind in [AgentKind::Pi, AgentKind::Opencode, AgentKind::Antigravity] {
            assert!(kind.profile().plan_review.is_none(), "{kind:?} hands no plan over");
        }
    }

    #[test]
    fn grok_takes_what_is_said_of_its_plan_with_the_answer() {
        let ask = json!({ "sessionId": "s", "toolCallId": "c", "planContent": "1. 改" });
        let read = AgentKind::Grok.profile().plan_review.unwrap();
        assert!(read("session/request_permission", &ask).is_none());
        let plan = read("_x.ai/exit_plan_mode", &ask).unwrap();
        assert_eq!(plan.text, "1. 改");
        let ids: Vec<_> = options(&plan.params).iter().map(|o| (o.id.clone(), o.plan)).collect();
        assert_eq!(
            ids,
            [
                ("approve".to_string(), Some(A::Approve)),
                ("revise".into(), Some(A::Revise)),
                ("drop".into(), Some(A::Drop))
            ]
        );
        let reply = plan.reply.unwrap();
        assert_eq!(reply(Some(A::Approve), ""), json!({ "outcome": "approved" }));
        assert_eq!(reply(Some(A::Revise), "大写"), json!({ "outcome": "cancelled", "feedback": "大写" }));
        assert_eq!(reply(Some(A::Drop), ""), json!({ "outcome": "abandoned" }));
        assert_eq!(reply(None, ""), json!({ "outcome": "cancelled" }), "withdrawn, nothing is approved");
    }
}
