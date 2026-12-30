//! The composition root's tests, the ones that need the whole service rather than one part:
//! `flow` runs the service end to end against a scripted ACP agent, for the flows that cross
//! several leaf packages; `upgrade` reads data upgraded by `janus_migrations` with today's code;
//! `common_tools` holds the roles' tools of one name to one definition.

mod common_tools;
mod flow;
mod upgrade;
