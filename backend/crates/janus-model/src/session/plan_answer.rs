//! What an answer to a plan an agent hands over from its plan mode does, in Janus's words whatever the
//! agent wrote: each option of such a request names it as `plan` (`kinds::plan_review`).

use crate::session::permission::PermissionKind;
use janus_base::lang::Lang;
use serde_json::Value;

janus_base::wire_enum! {
    /// What one of a plan's answers does. What the agent goes on in once it is approved is the agent's own
    /// offer, never Janus's choice.
    pub enum PlanAnswer {
        /// It starts on the plan; the option does not say how it asks from then on.
        Approve = "approve",
        /// It starts, and asks before each edit.
        ApproveAsking = "approve_asking",
        /// It starts, and edits without asking.
        ApproveEdits = "approve_edits",
        /// It starts, and judges by itself what to ask.
        ApproveAuto = "approve_auto",
        /// It starts, and asks nothing.
        ApproveAll = "approve_all",
        /// It goes on planning, by what the person says of the plan; with nothing said the turn just ends.
        Revise = "revise",
        /// It gives the plan up.
        Drop = "drop",
    }
}

impl PlanAnswer {
    /// The answer `option` of a plan is; none for an option of any other request.
    pub fn of(option: &Value) -> Option<PlanAnswer> {
        option["plan"].as_str().and_then(PlanAnswer::parse)
    }

    /// What an option of ACP kind `kind` is when its agent's ids say nothing more.
    pub fn by_kind(kind: PermissionKind) -> PlanAnswer {
        if kind.allows() { PlanAnswer::Approve } else { PlanAnswer::Revise }
    }

    pub fn word(self, l: Lang) -> &'static str {
        match self {
            PlanAnswer::Approve => l.pick("同意，开始做", "Approve and Start"),
            PlanAnswer::ApproveAsking => l.pick("同意，改文件前问我", "Approve, Ask Before Edits"),
            PlanAnswer::ApproveEdits => l.pick("同意，改文件不用问", "Approve, Accept Edits"),
            PlanAnswer::ApproveAuto => l.pick("同意，由它判断要不要问", "Approve, Let It Judge When to Ask"),
            PlanAnswer::ApproveAll => l.pick("同意，都不用问", "Approve, Don’t Ask Again"),
            PlanAnswer::Revise => l.pick("让它改", "Ask for Changes"),
            PlanAnswer::Drop => l.pick("不做", "Don’t Do It"),
        }
    }
}
