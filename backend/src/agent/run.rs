//! The third layer of agents, runs: getting one or more agents through a piece of work. Chats and
//! teams are both built on it. `model` holds a run's types and rules, `orchestrator` drives runs and
//! `view` is what a run's event log comes to for the person.

pub(crate) mod model;
pub(crate) mod orchestrator;
pub(crate) mod view;
