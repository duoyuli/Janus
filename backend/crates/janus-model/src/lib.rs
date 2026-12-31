//! `janus-model`: the types and rules of Janus's data that need neither `App` nor the database: a
//! record (a goal run or a Solo), its status, the operations on it and its event log (`record`); a
//! goal run's parts, issues, subtasks and traces (`run`); a Solo's action rule (`solo`); what a session gives the rest as data
//! (`session`); the tools a session has on the `janus` server (`tools`); a chat's records (`chat`) and the work it hands out
//! (`dispatch`); what a call of these tools is to whoever reads (`calls`), and how a conversation shows what
//! was done with them (`shown`);
//! a digital employee's file (`employee`); what holds a record's work up until someone acts and
//! what a record asks of the person (`pending`), how one agent's words are put to another (`quote`), an inbox entry (`inbox`), and JSON fields read the
//! way the events carry them (`json`); image attachments (`attachments`); worktrees on the
//! person's repository (`worktrees`); a Loop's schedule (`schedule`); and the seats agents take
//! (`seats`). It stands on `janus-base` alone.

pub mod attachments;
pub mod calls;
pub mod chat;
pub mod dispatch;
pub mod employee;
pub mod inbox;
pub mod json;
pub mod loops;
pub mod memory;
pub mod pending;
pub mod quote;
pub mod record;
pub mod run;
pub mod schedule;
pub mod seats;
pub mod session;
pub mod shown;
pub mod solo;
pub mod testkit;
pub mod tools;
pub mod who;
pub mod worktrees;
