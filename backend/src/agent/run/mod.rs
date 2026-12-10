//! The third layer of agents, runs: getting one or more agents through a piece of work. Chats and
//! teams are both built on it. `model` holds a run's types and rules, `orchestrator` drives runs and
//! `view` is what a run's event log comes to for the person. What a goal, a chat, a Loop or a
//! consolidation tells its sessions and which `janus` tools they have goes in through
//! `kind::RunSpec`; the goal's board is still part of the machinery (see `kind`).

pub(crate) mod kind;
pub(crate) mod model;
pub(crate) mod orchestrator;
pub(crate) mod view;
