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
use janus_model::chat::ChatOpening;
use janus_model::loops::LoopGlance;
use janus_model::record::status::RunOrigin;
use janus_model::run::merge::MergeBack;
use janus_model::run::origin::Origin;
use janus_model::session::message::LastSaid;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

/// What a port's `async` method returns: a future the caller awaits, boxed so the port stays a
/// trait object.
pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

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

/// What the other parts ask of goal runs: a Loop and the steward put a goal on a team's queue, a
/// Loop and the team memory's consolidation read what a run delivered. Goal runs answer it.
pub trait GoalRuns: Send + Sync {
    /// Put `goal` on the queue of `team` for `origin`: checked now (the team, its members, their
    /// agents) so whoever asked hears at once, started with a free slot before this returns. The
    /// new run's id.
    fn enqueue<'a>(&'a self, team: &'a str, goal: &'a str, origin: Origin) -> Boxed<'a, Result<String>>;

    /// Put `goal` (with its `images`) on the queue of `team` as run `id`, chosen by whoever asked
    /// before it is queued, and hand out free slots in the background: they hear at once that it
    /// is queued, not once it is set up.
    fn enqueue_now(&self, id: &str, team: &str, goal: &str, images: &[Value], origin: Origin) -> Result<()>;

    /// Run `run_id`'s last delivery as one text (`janus_model::run::merge::delivery_text`), with
    /// where the result is now; `None` before it delivered.
    fn last_delivery_text(&self, run_id: &str) -> Option<String>;

    /// Whether the person paused run `run_id` (the service's memory, gone at a restart).
    fn paused(&self, run_id: &str) -> bool;

    /// Every run's merge-backs at or after `since` (ms), oldest first.
    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>>;
}

/// What the steward asks of the Solos: start a chat, see the teams' Loops, wake one. The Solo
/// kinds (chats, Loops) answer it.
pub trait SoloStarts: Send + Sync {
    /// Start chat `c` for `origin` (the steward's: `RunOrigin::Steward`); its id. With an Agent
    /// itself, the chat has the model, effort and controls the person last chatted with it in.
    fn start_chat(&self, c: ChatOpening, origin: RunOrigin) -> Result<String>;

    /// Every team's Loops, each with whether it is awake now.
    fn loops(&self) -> Result<Vec<LoopGlance>>;

    /// Wake Loop `id` now, as when the person wakes it; an error when there is no such Loop.
    fn wake_loop_now(&self, id: &str) -> Result<()>;
}
