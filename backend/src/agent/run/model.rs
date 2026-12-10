//! A run's types and rules that need neither `App` nor the database: its kinds and states, what the
//! person may do to it, the kinds of event, diffs as the person reads them, and worktrees.

pub(crate) mod diff;
pub(crate) mod events;
pub(crate) mod run_ops;
pub(crate) mod status;
pub(crate) mod worktrees;
