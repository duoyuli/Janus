//! A goal run's types and rules that need neither `App` nor the database: the states of its
//! parts, what its events carry, diffs as the person reads them, subtasks, acceptance evidence and
//! what the work left in the working directory, and what the person may do to it now.

pub(crate) mod diff;
pub(crate) mod event_data;
pub(crate) mod evidence;
pub(crate) mod ops;
pub(crate) mod status;
pub(crate) mod subtasks;
pub(crate) mod traces;
