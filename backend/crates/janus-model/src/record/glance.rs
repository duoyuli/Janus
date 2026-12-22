//! A record as a list names it, for a part that only reads the lists (the steward's overview).

use janus_base::pill::Pill;

/// One record as the run lists show it.
#[derive(Clone, Debug)]
pub struct RecordGlance {
    pub id: String,
    /// What it is called in the lists.
    pub title: String,
    /// Its state in a word or two.
    pub label: Pill,
    /// The project it is one of, by id; `None` for a chat, or a run whose project no one can tell.
    pub project: Option<String>,
    /// That project's name now, or as the run recorded it when the project is gone.
    pub project_name: Option<String>,
}
