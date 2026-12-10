//! A goal's types and rules that need neither `App` nor the database: subtasks, acceptance evidence,
//! what the work left in the working directory, and when a lead's goal settles.

pub(crate) mod evidence;
pub(crate) mod goal_settle;
pub(crate) mod subtasks;
pub(crate) mod traces;
