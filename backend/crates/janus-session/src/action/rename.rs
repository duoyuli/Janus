//! The person gives a goal run or a chat its title (`rename`), the same way for both, whether it
//! is live or not: nothing is said to its sessions.

use crate::registry::Registry;
use crate::{Holder, Sessions};
use anyhow::Result;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::title::given_title;
use serde_json::json;

impl Sessions {
    /// The person gives record `row`, one of `held`, its title: kept as `given_title` has it, on
    /// record as `run.renamed`, and the lists hear of it. From then on the title is theirs: a
    /// chat's first message does not replace it, nor does taking that message back clear it
    /// (`retract`), and a goal run's goal stays as it was. The same title again records nothing.
    // @project-doc docs/domains/20261031-run_lifecycle.md#record_title
    pub fn rename<H: Holder>(&self, held: &Registry<H>, row: &RecordRow, title: &str) -> Result<()> {
        let title = given_title(row.kind, title)?;
        // Already theirs and already stored: two renames at once may have stored the other.
        let given = self.k.db.latest_event(&row.id, EventKind::RunRenamed)?.and_then(|e| e.data);
        if row.title == title && given.is_some_and(|d| d["title"] == title) {
            return Ok(());
        }
        let e = ev(EventKind::RunRenamed, Actor::User, format!("改名为「{title}」")).data(json!({ "title": title }));
        self.note(held, &row.id, e)?;
        self.k.db.set_title(&row.id, row.kind.owner(), &title)?;
        self.k.tell(Happened::Relisted(&row.id));
        Ok(())
    }
}
