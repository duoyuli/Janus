//! A record as a list names it, for a part that only reads the lists (the steward's overview).

use janus_base::pill::Pill;

/// One record as the lists show it.
#[derive(Clone, Debug)]
pub struct RecordGlance {
    pub id: String,
    /// What it is called in the lists.
    pub title: String,
    /// Its state in a word or two.
    pub label: Pill,
    /// The person or Janus paused it, or a restart interrupted it while the person had it paused.
    pub paused: bool,
    /// The project it was made in, by id; `None` for a temporary chat.
    pub project: Option<String>,
    /// That project's name now, or as the record keeps it when the project is gone.
    pub project_name: Option<String>,
}
