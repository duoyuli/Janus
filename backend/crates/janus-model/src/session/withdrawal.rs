//! Why a question the lead handed the person was withdrawn while the run goes on
//! (`decision.withdrawn`): what the session layer writes when it withdraws one, and what the view
//! and the event's words read back.

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::wire_enum;
use serde_json::json;

wire_enum! {
    /// Why a question the lead handed the person (`Pending::outlives_session`) was withdrawn
    /// while the run goes on: `decision.withdrawn`'s `data.reason`. Other withdrawals say why in
    /// their text only.
    pub enum Withdrawal {
        /// The person accepted the delivery the question was left with.
        Accepted = "accepted",
        /// The person answered it in the lead's conversation instead of on the card, and the lead
        /// withdrew it (`settle_questions`).
        Replied = "replied",
    }
}

impl Withdrawal {
    /// What it says to the person in `l`; in Chinese it is also the event's text.
    pub fn text(self, l: Lang) -> &'static str {
        match self {
            Withdrawal::Accepted => l.pick(
                "你验收了这次交付，负责人的这个问题不再等回答",
                "You accepted the delivery, so this question of the lead's no longer waits for an answer",
            ),
            Withdrawal::Replied => l.pick(
                "你在对话里回复了负责人，这个问题不再等你回答",
                "You replied to the lead in the conversation, so this question no longer waits for you",
            ),
        }
    }

    /// What the question's post says in `l` once it was withdrawn so.
    pub fn settled(self, l: Lang) -> &'static str {
        match self {
            Withdrawal::Accepted => l.pick("已撤回：你验收了交付", "Withdrawn: you accepted the delivery"),
            Withdrawal::Replied => {
                l.pick("已撤回：你在对话里回复了负责人", "Withdrawn: you replied to the lead in the conversation")
            }
        }
    }

    /// `decision.withdrawn` for the lead's question `key`, by whoever withdrew it: Janus on
    /// acceptance, the lead on a reply.
    pub fn event(self, key: &str) -> Ev {
        let by = match self {
            Withdrawal::Accepted => Actor::Janus,
            Withdrawal::Replied => Actor::Lead,
        };
        ev(EventKind::DecisionWithdrawn, by, self.text(Lang::Zh)).data(json!({ "key": key, "reason": self.as_str() }))
    }
}
