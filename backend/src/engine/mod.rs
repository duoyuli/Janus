//! What makes an Agent work for the person, whatever it works on: the ACP connection (`acp`) and
//! how a process starts (`launch`), the session layer (`session`) and the tools a session has
//! (`tools`), a record and its event log (`record`), what a log comes to for the person (`view`)
//! and what the person does to a record (`action`), Solos (`solo`), and where goal runs and Solos
//! meet (`holding`). An Agent's checks and sign-in (`checks`) open a session too. The Agent
//! itself is `agents`; what a team, a chat or the steward does with the engine is theirs.
// @project-doc docs/architecture/20261116-modules.md#agent_parts

pub(crate) mod acp;
pub(crate) mod action;
pub(crate) mod checks;
pub(crate) mod holding;
pub(crate) mod launch;
pub(crate) mod record;
pub(crate) mod session;
pub(crate) mod solo;
pub(crate) mod tools;
pub mod view;
