//! What the session layer asks of the parts above it besides its holders (`Holder`): 「关于你」
//! for a session starting, and what the person said last in a conversation before it is taken
//! back. Like `Holder`, they name the session layer's own types and live with it; the service
//! hands their implementations to `Sessions::new`.

use anyhow::Result;
use janus_base::lang::Lang;
use janus_model::session::AboutYou;
use janus_model::session::message::{LastSaid, WaitingSaid};

/// 「关于你」 as the person's wiki has it now, which a session starts with: the steward's wiki
/// answers it; `Sessions::about_you` asks.
pub trait AboutYouSource: Send + Sync {
    /// The section in `l`; `None` when the person turned it off for every session (设置 › 管家 ›
    /// 隐私) or their page has nothing for it.
    fn about_you(&self, l: Lang) -> Option<AboutYou>;
}

/// What the person said last in a conversation, as the record view folds the log: the view
/// answers it; taking a message back asks (`Sessions::check_retract`).
pub trait SaidSource: Send + Sync {
    /// The person's newest message in the conversation of `subtask` (or of `member` outside any
    /// subtask) in record `record_id`; `None` when there is no such record or they said nothing
    /// there.
    fn last_said(&self, record_id: &str, subtask: Option<&str>, member: Option<&str>) -> Result<Option<LastSaid>>;

    /// The person's message `id` in that conversation, while it waits to go in; `None` once it went in, was taken
    /// back, or is none of theirs there.
    fn waiting(
        &self,
        record_id: &str,
        id: &str,
        subtask: Option<&str>,
        member: Option<&str>,
    ) -> Result<Option<WaitingSaid>>;
}
