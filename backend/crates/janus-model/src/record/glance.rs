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
    /// The team it is one of, by id; `None` for a chat, or a run whose team no one can tell.
    pub team: Option<String>,
    /// That team's name now, or as the run recorded it when the team is gone.
    pub team_name: Option<String>,
}
