//! The ports between Janus's parts: what a part asks of a part above it or beside it, as a trait
//! that names only the data types of `janus-model`. The part that knows the answer implements it,
//! and the service hands the implementation to the part that asks where it puts them together
//! (`Sessions::new`), so neither package depends on the other
//! (docs/decisions/20261219-ports_between_packages.md).
//!
//! A port says which way a call goes, not what kinds there are: a closed set (the kinds of a
//! record, of an agent) is still one `match` listing each.

use anyhow::Result;
use janus_base::lang::Lang;
use janus_model::session::message::LastSaid;

/// 「关于你」 as the person's wiki has it now, which a session starts with: the steward's wiki
/// answers it; the session layer asks (`Sessions::about_you`).
// @project-doc docs/domains/20261206-steward_wiki.md#about_you
pub trait AboutYou: Send + Sync {
    /// The section in `l`; `None` when the person turned it off for every session (设置 › 管家 ›
    /// 隐私) or their page has nothing for it.
    fn about_you(&self, l: Lang) -> Option<janus_model::session::AboutYou>;
}

/// What a record's log comes to for the person, as the record view folds it: the view answers it;
/// the session layer, the lists and the steward ask.
pub trait RecordViews: Send + Sync {
    /// The person's newest message in the conversation of `subtask` (or of `member` outside any
    /// subtask) in record `record_id`; `None` when there is no such record or they said nothing
    /// there.
    fn last_said(&self, record_id: &str, subtask: Option<&str>, member: Option<&str>) -> Result<Option<LastSaid>>;
}
