//! Goal runs: a team's lead pursuing a goal with its collaborators, on a board, to a delivery. Beside
//! Solos (`agent::solo`) on the session layer, and knowing nothing of them. `model` holds a run's
//! types and rules and `orchestrator` drives runs; what its log comes to for the person is the
//! record view (`agent::view`), which a Solo's log comes to as well.

pub(crate) mod model;
pub(crate) mod orchestrator;
