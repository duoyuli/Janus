//! Runs: a team's lead pursuing a goal with its collaborators, on a board, to a delivery. The
//! fourth layer of agents, beside Solos (`agent::solo`), both on the session layer. `model` holds
//! a run's types and rules, `orchestrator` drives runs and `view` is what an event log comes to
//! for the person (a Solo's too, while Solos are kept with the runs).

pub(crate) mod model;
pub(crate) mod orchestrator;
pub(crate) mod view;
