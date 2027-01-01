//! `janus-base`: mechanisms every part of Janus uses and none of them owns: the time and ids, text
//! cut to fit, enums sent as fixed strings, the language agents are spoken to in, front matter, the
//! configuration, locks that only take turns, Janus home's layout, git, what macOS and Windows do
//! differently (`sys`), starting processes and ending one with what it started, searching text by its terms,
//! reading a long record in numbered parts, and what went wrong said so the person knows what to do. It
//! depends on no other package of Janus.

pub mod config;
pub mod files;
pub mod front_matter;
pub mod git;
pub mod lang;
pub mod layout;
pub mod numbered;
pub mod paths;
pub mod pill;
pub mod problem;
pub mod process;
pub mod search;
pub mod sys;
pub mod terminal;
pub mod testkit;
pub mod text;
pub mod turn;
pub mod util;
pub mod wire;
