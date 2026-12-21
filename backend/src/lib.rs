//! The composition root: `App` built from every part's service object (`app`), their routes
//! merged behind the device guard (`api`), the `janus` command that sets Janus up from a terminal
//! (`cli`), and the start (`start`). The parts are packages of their own (`crates/`); what is here
//! only puts them together, and its tests (`tests`) are the flows that cross several of them and
//! the reads of upgraded data with today's code.
//! The `janus` binary (`main.rs`) only runs `start::main`, so it compiles no tests of its own.

mod api;
mod app;
mod cli;
pub mod start;
#[cfg(test)]
mod tests;
