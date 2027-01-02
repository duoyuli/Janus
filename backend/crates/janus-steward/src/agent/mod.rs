//! The steward's own agent: the conversation's agent that stays (`conversation`), the background's
//! queue of jobs (`back`), what it and the background are at (`work`), what it is told (`prompts`), the only things it can do (`tools`),
//! what one of its turns had done when it was cut off (`cut_off`), what was said earlier in the conversation (`earlier`), the library's skills and MCP servers as tools of the conversation's agent (`library`), its shell
//! (`shell`), sending the person a file in their chat app (`send_file`), telling a run that goes round in circles (`loops`), and what went wrong calling its
//! model, said so the person knows what to change (`model_error`).

pub(crate) mod back;
pub(crate) mod conversation;
mod cut_off;
pub(crate) mod earlier;
pub(crate) mod library;
pub(crate) mod loops;
pub(crate) mod model_error;
pub(crate) mod prompts;
pub(crate) mod send_file;
pub(crate) mod shell;
pub(crate) mod stops;
pub(crate) mod tools;
pub mod work;

#[cfg(test)]
mod at_work_tests;
#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod cut_off_tests;
#[cfg(test)]
mod earlier_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod shell_tests;
#[cfg(test)]
pub(crate) mod waits_tests;
