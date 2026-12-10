//! Goals: a team's lead orchestrating collaborators on a shared board. The lead's session and tools,
//! the board's tools and messages, subtasks' attempts and hand-ins, the lead's report and the
//! dispatch queue goal runs wait in.

pub(crate) mod attempt_session;
pub(crate) mod attempts;
pub(crate) mod board_entries;
pub(crate) mod board_tools;
pub(crate) mod board_views;
pub(crate) mod hand_in;
pub(crate) mod lead;
pub(crate) mod lead_tools;
pub(crate) mod model;
pub(crate) mod queue;
pub(crate) mod report;
pub(crate) mod resume;
