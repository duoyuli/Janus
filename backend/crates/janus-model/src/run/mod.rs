//! A goal run's types and rules that need neither `App` nor the database: the states of its
//! parts, what its events carry, diffs as the person reads them, subtasks, acceptance evidence and
//! what the work left in the working directory, and what the person may do to it now.

pub mod diff;
pub mod event_data;
pub mod evidence;
pub mod merge;
pub mod ops;
pub mod origin;
pub mod status;
pub mod subtasks;
pub mod traces;
