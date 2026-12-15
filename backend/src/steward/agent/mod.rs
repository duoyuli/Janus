//! The steward's own agent: the conversation's agent that stays (`conversation`), the background's
//! queue of jobs (`back`), what it and the background are at (`work`), what it is told (`prompts`), the only things it can do (`tools`),
//! the library's skills and MCP servers as tools of the conversation's agent (`library`), its shell
//! (`shell`), telling a run that goes round in circles (`loops`), and what went wrong calling its
//! model, said so the person knows what to change (`model_error`).

pub(in crate::steward) mod back;
pub(in crate::steward) mod conversation;
pub(in crate::steward) mod library;
pub(in crate::steward) mod loops;
pub(in crate::steward) mod model_error;
pub(in crate::steward) mod prompts;
pub(in crate::steward) mod shell;
pub(in crate::steward) mod tools;
pub mod work;

#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod shell_tests;
