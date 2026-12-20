//! What the setup screens read (`GET /api/setup` and the pages under it): whether work can start
//! (`readiness`) and the words each page shows (`view`). The objects themselves are their owners':
//! agents (`janus_agents`), digital employees (`janus_library::employee`), teams (`crate::team`) and the
//! library (`janus_library`); the person's language and time zone are `janus_kernel::prefs`.

pub mod readiness;
pub(crate) mod view;
