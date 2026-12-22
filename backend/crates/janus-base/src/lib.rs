//! `janus-base`: mechanisms every part of Janus uses and none of them owns: the time and ids, text
//! cut to fit, enums sent as fixed strings, the language agents are spoken to in, front matter, the
//! configuration, locks that only take turns, Janus home's layout, git, ending a process group,
//! searching text by its terms, and what went wrong said so the person knows what to do. It
//! depends on no other package of Janus (docs/architecture/20261116-modules.md#packages).

pub mod config;
pub mod files;
pub mod front_matter;
pub mod git;
pub mod lang;
pub mod layout;
pub mod pill;
pub mod problem;
pub mod process;
pub mod search;
pub mod testkit;
pub mod text;
pub mod turn;
pub mod util;
pub mod wire;
