//! A goal run at a glance, as the steward tells the person where it is: the goal it works toward
//! now, its board, and what its lead said last. The run's view works it out (`RecordViews`).

/// Where a goal run is, from its view.
#[derive(Clone, Debug, Default)]
pub struct GoalGlance {
    /// The goal it works toward now: the one the lead set last, or the one it was given.
    pub goal: String,
    /// Each subtask on its board, in the board's order.
    pub subtasks: Vec<SubtaskGlance>,
    /// What the lead said last, if it said anything.
    pub lead_said: Option<String>,
}

/// One subtask of a board at a glance: its title, its state in a word or two, who does
/// it and what they handed in last.
#[derive(Clone, Debug, Default)]
pub struct SubtaskGlance {
    pub title: String,
    pub state: String,
    pub who: String,
    /// Empty until they handed something in.
    pub result: String,
}
