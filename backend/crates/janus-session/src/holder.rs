//! What the session layer asks of whoever holds its sessions (a goal run, or a Solo): their hub,
//! whether they were stopped, and what to do once an event is written. Only the two holders
//! implement it; it is here so the session layer does not depend on them. A holder keeps a handle on
//! the part above that made it, so its hooks are called with nothing of that part.

use super::Hub;
use super::ctx::Ctx;
use super::steer::Msg;
use janus_base::layout::{Layout, RecordDirs};
use janus_model::record::Actor;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::SessionKey;
use janus_model::session::first_asked::FirstAsked;
use serde_json::Value;
use std::sync::Arc;

/// What has to be done before a prompt goes out (`Holder::before_prompt`), or before a turn is over
/// (`Conversant::turn_streamed`).
pub type Before = std::pin::Pin<Box<dyn Future<Output = ()> + Send>>;

pub trait Holder {
    /// The holder's own state, under the hub's lock with its sessions'.
    type Own: Own;

    fn hub(&self) -> &Hub<Self::Own>;

    /// An event went into the holder's log: a goal run wakes its board and its lead.
    fn written(&self, e: &Event);

    /// Where the holder keeps its files under Janus home.
    fn dirs(&self, layout: &Layout) -> RecordDirs;

    /// The person can take over its sessions, which then wait for their messages after a turn
    /// (a goal run's); otherwise stopping a turn only stops it.
    fn takes_over(&self) -> bool;

    /// The person is told when one of its sessions waits long for an agent seat (a goal run's, a
    /// Loop's); the person's own chats and a consolidation are not watched.
    fn tells_waits(&self) -> bool;

    /// A tool call of the session `ctx` speaks for ended, recorded at `seq`; `edited` are the files
    /// it changed. A goal run watches for calls going in circles and keeps the run's traces.
    fn call_ended(&self, ctx: &Ctx<'_>, entry: &Value, edited: &[String], seq: i64);

    /// A prompt is about to go to the session `ctx` speaks for, which goes out once this is done: what
    /// works in the person's own folder looks first at what is there. The agent does nothing before it has
    /// the prompt.
    fn before_prompt(&self, _ctx: &Ctx<'_>) -> Before {
        Box::pin(std::future::ready(()))
    }

    /// Whether `call` of the session `ctx` speaks for is the sleep its lead waits for its board in
    /// (Codex's, `NativeWait::Sleep`), which a message ends.
    fn sleeps_in(&self, _ctx: &Ctx<'_>, _call: &Value) -> bool {
        false
    }

    /// Its lead fell asleep in such a call: it hears at once what came to its board before.
    fn fell_asleep(&self) {}

    /// Whether its lead, asleep in such a call, has something coming that wakes it. Otherwise its
    /// sleep is no wait: Janus asks it about its goal, and its silence counts.
    fn wakes_sleeper(&self) -> bool {
        false
    }

    /// The member whose session `seat` is: the main session's, or the one holding a goal's
    /// subtask (`None` when there is no such subtask).
    fn seat_member(&self, seat: &SessionKey) -> Option<String>;

    /// Who did what the session in `seat` did, as the log names them: a subtask's session is its
    /// member's, whom the log and the audit know by name, not the subtask's.
    fn seat_actor(&self, seat: &SessionKey) -> Actor {
        self.seat_member(seat).map_or_else(|| Actor::of(seat.who()), |m| Actor::of(&m))
    }

    /// The session in `seat` called library tool `tool` of `server` through the router. A goal
    /// run puts its lead's calls after handing out subtasks in front of it.
    fn routed_call_ended(&self, seat: &SessionKey, tool: &str, server: &str);

    /// Its status changed (`Sessions::status_moved`): a goal run that stops working frees its slot for
    /// the next queued one.
    fn status_changed(&self);

    /// A wait for an Agent's quota ended by itself, as the Agent answered again (`turn_answered`):
    /// what waited for it goes on.
    fn quota_settled(&self);

    /// Its main session's agent waits in its own way for work still open (a goal's lead on its
    /// board): its quiet is not a sign the goal is done.
    fn waits_for_board(&self) -> bool;

    /// Work its main session's agent handed out goes on by itself (a goal's subtasks and critiques).
    fn work_open(&self) -> bool;

    /// The person hands back the session `ctx` speaks for: what its agent has not heard of and
    /// nobody else would tell it, a message put on record as one Janus sends it. A goal's lead
    /// hears what came to its board once its goal ended, when it no longer reads it by itself.
    fn missed_while_held(&self, _ctx: &Ctx<'_>) -> Option<Msg> {
        None
    }

    /// Who hears an approval of the session `ctx` speaks for before the person: whoever handed out the
    /// work. None when it goes straight to the person.
    fn approval_goes_to(&self, _ctx: &Ctx<'_>) -> Option<FirstAsked> {
        None
    }

    /// Approval `key` is on record as `first`'s to decide: they are told of it.
    fn approval_put(&self, _key: &str, _first: &FirstAsked) {}

    /// Its session may be in its agent's plan mode: the person's chat. The others get on with what they were
    /// given, with nobody there to approve a plan.
    fn plans(&self) -> bool {
        false
    }

    /// Its sessions may operate this computer where their agent can (`computer_use`): not those of a
    /// consolidation, background work nobody follows.
    fn operates_computer(&self) -> bool;
}

/// The holder's own state, as far as its sessions care.
pub trait Own {
    /// The holder was stopped (a goal run cancelled): no session opens or waits any more.
    fn stopped(&self) -> bool;

    /// Where the holder stands.
    fn status(&self) -> RecordStatus;

    /// Take on `status`, already checked and stored (`Sessions::move_status`).
    fn take_status(&mut self, status: RecordStatus);
}

impl<H: Holder + ?Sized> Holder for Arc<H> {
    type Own = H::Own;

    fn hub(&self) -> &Hub<H::Own> {
        (**self).hub()
    }

    fn written(&self, e: &Event) {
        (**self).written(e)
    }

    fn dirs(&self, layout: &Layout) -> RecordDirs {
        (**self).dirs(layout)
    }

    fn takes_over(&self) -> bool {
        (**self).takes_over()
    }

    fn tells_waits(&self) -> bool {
        (**self).tells_waits()
    }

    fn call_ended(&self, ctx: &Ctx<'_>, entry: &Value, edited: &[String], seq: i64) {
        (**self).call_ended(ctx, entry, edited, seq)
    }

    fn before_prompt(&self, ctx: &Ctx<'_>) -> Before {
        (**self).before_prompt(ctx)
    }

    fn sleeps_in(&self, ctx: &Ctx<'_>, call: &Value) -> bool {
        (**self).sleeps_in(ctx, call)
    }

    fn fell_asleep(&self) {
        (**self).fell_asleep()
    }

    fn wakes_sleeper(&self) -> bool {
        (**self).wakes_sleeper()
    }

    fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        (**self).seat_member(seat)
    }

    fn routed_call_ended(&self, seat: &SessionKey, tool: &str, server: &str) {
        (**self).routed_call_ended(seat, tool, server)
    }

    fn status_changed(&self) {
        (**self).status_changed()
    }

    fn quota_settled(&self) {
        (**self).quota_settled()
    }

    fn waits_for_board(&self) -> bool {
        (**self).waits_for_board()
    }

    fn work_open(&self) -> bool {
        (**self).work_open()
    }

    fn missed_while_held(&self, ctx: &Ctx<'_>) -> Option<Msg> {
        (**self).missed_while_held(ctx)
    }

    fn approval_goes_to(&self, ctx: &Ctx<'_>) -> Option<FirstAsked> {
        (**self).approval_goes_to(ctx)
    }

    fn approval_put(&self, key: &str, first: &FirstAsked) {
        (**self).approval_put(key, first)
    }

    fn operates_computer(&self) -> bool {
        (**self).operates_computer()
    }

    fn plans(&self) -> bool {
        (**self).plans()
    }
}

impl<H: Holder + ?Sized> Holder for &H {
    type Own = H::Own;

    fn hub(&self) -> &Hub<H::Own> {
        (**self).hub()
    }

    fn written(&self, e: &Event) {
        (**self).written(e)
    }

    fn dirs(&self, layout: &Layout) -> RecordDirs {
        (**self).dirs(layout)
    }

    fn takes_over(&self) -> bool {
        (**self).takes_over()
    }

    fn tells_waits(&self) -> bool {
        (**self).tells_waits()
    }

    fn call_ended(&self, ctx: &Ctx<'_>, entry: &Value, edited: &[String], seq: i64) {
        (**self).call_ended(ctx, entry, edited, seq)
    }

    fn before_prompt(&self, ctx: &Ctx<'_>) -> Before {
        (**self).before_prompt(ctx)
    }

    fn sleeps_in(&self, ctx: &Ctx<'_>, call: &Value) -> bool {
        (**self).sleeps_in(ctx, call)
    }

    fn fell_asleep(&self) {
        (**self).fell_asleep()
    }

    fn wakes_sleeper(&self) -> bool {
        (**self).wakes_sleeper()
    }

    fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        (**self).seat_member(seat)
    }

    fn routed_call_ended(&self, seat: &SessionKey, tool: &str, server: &str) {
        (**self).routed_call_ended(seat, tool, server)
    }

    fn status_changed(&self) {
        (**self).status_changed()
    }

    fn quota_settled(&self) {
        (**self).quota_settled()
    }

    fn waits_for_board(&self) -> bool {
        (**self).waits_for_board()
    }

    fn work_open(&self) -> bool {
        (**self).work_open()
    }

    fn missed_while_held(&self, ctx: &Ctx<'_>) -> Option<Msg> {
        (**self).missed_while_held(ctx)
    }

    fn approval_goes_to(&self, ctx: &Ctx<'_>) -> Option<FirstAsked> {
        (**self).approval_goes_to(ctx)
    }

    fn approval_put(&self, key: &str, first: &FirstAsked) {
        (**self).approval_put(key, first)
    }

    fn operates_computer(&self) -> bool {
        (**self).operates_computer()
    }

    fn plans(&self) -> bool {
        (**self).plans()
    }
}

/// Returned when the person stops the holder (cancels a run, deletes a chat); callers stop
/// quietly instead of recording a failure.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("已取消")
    }
}

impl std::error::Error for Cancelled {}
