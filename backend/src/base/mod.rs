//! Mechanisms every part of Janus uses and none of them owns: the time and ids, text cut to fit,
//! enums sent as fixed strings, the language agents are spoken to in, front matter, the
//! configuration, locks that only take turns, Janus home's layout, git, ending a process group,
//! searching text by its terms, and what went wrong said so the person knows what to do. Nothing here knows `App`, the
//! database or a run.

pub(crate) mod config;
pub(crate) mod front_matter;
pub(crate) mod git;
pub(crate) mod lang;
pub(crate) mod layout;
pub(crate) mod pill;
pub(crate) mod problem;
pub(crate) mod process;
#[cfg(test)]
pub(crate) mod scratch;
pub(crate) mod search;
#[cfg(test)]
pub(crate) mod testkit;
pub(crate) mod text;
pub(crate) mod turn;
pub(crate) mod util;
pub(crate) mod wire;
