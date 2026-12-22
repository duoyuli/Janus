//! A goal run's types and rules that need neither `App` nor the database: the states of its
//! parts, what its events carry, diffs as the person reads them, subtasks, finding fault with the
//! work (`critique`) and what was found (`issues`), acceptance evidence and what the work left in the working directory, what a delivery left unfinished (`unfinished`), what
//! the person may do to it now, and where it is at a glance (`glance`).

pub mod critique;
pub mod diff;
pub mod event_data;
pub mod evidence;
pub mod glance;
pub mod issues;
pub mod merge;
pub mod ops;
pub mod origin;
pub mod status;
pub mod subtasks;
pub mod traces;
pub mod unfinished;
