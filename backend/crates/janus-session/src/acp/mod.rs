//! The first layer of agents, the Agent Client Protocol: the one way Janus talks to an agent. The
//! client (`client`, the only place the SDK is used), session updates turned into events (`updates`),
//! the files a message mentions (`mentions`), taking a session back to before a prompt (`rewind`) and how many agent processes may be open at once (`seats`).

pub mod client;
pub mod mentions;
pub(crate) mod rewind;
pub mod updates;
