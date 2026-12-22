//! What the other parts see of a project's Loops (`janus_ports::SoloStarts::loops`): enough to name
//! one, find its project and say whether it sleeps.

/// A Loop as another part sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopGlance {
    pub id: String,
    pub project: String,
    /// The Solo its session is.
    pub solo: String,
    /// What it is called: the name the person gave it, or the first line of its prompt.
    pub title: String,
    /// Whether the person paused its clock.
    pub paused: bool,
    /// Whether its session is at work on a wake now.
    pub awake: bool,
}
