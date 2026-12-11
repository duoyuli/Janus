//! A goal run's types and rules that need neither `App` nor the database: the states of its
//! parts, what its events carry, and diffs as the person reads them.

pub(crate) mod diff;
pub(crate) mod event_data;
pub(crate) mod status;
