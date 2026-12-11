//! A goal run's types and rules that need neither `App` nor the database: the states of its
//! parts, diffs as the person reads them, and worktrees.

pub(crate) mod diff;
pub(crate) mod event_data;
pub(crate) mod status;
pub(crate) mod worktrees;
