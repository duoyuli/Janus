//! The first layer of agents, the Agent Client Protocol: the one way Janus talks to an agent. The
//! client (`client`, the only place the SDK is used), session updates turned into events (`updates`)
//! and how many agent processes may be open at once (`seats`).

pub(crate) mod client;
pub(crate) mod seats;
pub(crate) mod updates;
