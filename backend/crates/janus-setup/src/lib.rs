//! `janus-setup`: what the setup screens read (`GET /api/setup` and the pages under it), whether
//! work can start (`readiness`) and the words each page shows (`view`), with their HTTP routes
//! (`api`). The objects themselves are their owners': agents (`janus_agents`), digital employees
//! and projects (`janus_library`); the person's language and time zone are `janus_kernel::prefs`. It
//! stands on `janus-agents` and `janus-library` (docs/architecture/20261116-modules.md#packages).

pub mod api;
pub mod readiness;
pub mod view;
