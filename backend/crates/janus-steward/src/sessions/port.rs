//! What was said in a chat or a goal run, for the parts whose agents look at one (`Conversations`).

use anyhow::Result;
use janus_base::lang::Lang;
use janus_kernel::Kernel;
use janus_kernel::records::RecordRow;
use std::sync::Arc;

/// Reads the logs in the database of the `Kernel` it holds.
pub struct Said(pub Arc<Kernel>);

impl janus_ports::Conversations for Said {
    fn said(&self, row: &RecordRow, entry: Option<i64>, l: Lang) -> Result<String> {
        super::said(&self.0.db, row, entry, &self.0.clock(), l)
    }
}
