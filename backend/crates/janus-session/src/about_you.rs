//! 「关于你」 for a session starting now: the person's wiki page answers it through a port
//! (`janus_ports::AboutYou`, the steward's), unless the team the session works for turned it off.

use crate::Sessions;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_library::team::Team;
use janus_model::session::AboutYou;

// @project-doc docs/architecture/20261116-modules.md#agent_parts
impl Sessions {
    /// 「关于你」 for a session starting now, in `l`, for the work of `team` (none for a chat):
    /// none when the person turned it off for every session (设置 › 管家 › 隐私) or for this team,
    /// or when their wiki page has nothing for it.
    // @project-doc docs/domains/20261206-steward_wiki.md#about_you
    pub fn about_you(&self, team: Option<&str>, l: Lang) -> Option<AboutYou> {
        if let Some(team) = team
            && self.k.db.get::<Team>(team).ok().flatten().is_some_and(|t| !t.about_you)
        {
            return None;
        }
        self.about_you.about_you(l)
    }

    /// The team record `run_id` works for, as its snapshot names it; `None` for a chat, or a
    /// record that names none.
    pub fn run_team(&self, run_id: &str) -> Option<String> {
        let row = self.k.db.record(run_id).ok()??;
        crate::RecordSnapshot::of(&row.snapshot).ok()?.team_id().map(str::to_owned)
    }
}
