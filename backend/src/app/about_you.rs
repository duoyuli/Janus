//! What a part asks of a part above it, answered at the composition root: 「关于你」 comes from the
//! steward's wiki (`steward::wiki::about_you`), and the holders of sessions, below the steward, ask
//! for it here without naming it; the team's own switch is the team's.

use crate::app::App;
use crate::base::lang::Lang;
use crate::engine::session::converse::AboutYou;
use crate::team::Team;

// @project-doc docs/architecture/20261116-modules.md#agent_parts
impl App {
    /// 「关于你」 for a session starting now, in `l`, for the work of `team` (none for a chat):
    /// none when the person turned it off for every session (设置 › 管家 › 隐私) or for this team,
    /// or when their wiki page has nothing for it.
    // @project-doc docs/domains/20261206-steward_wiki.md#about_you
    pub(crate) fn about_you(&self, team: Option<&str>, l: Lang) -> Option<AboutYou> {
        if let Some(team) = team
            && self.db.get::<Team>(team).ok().flatten().is_some_and(|t| !t.about_you)
        {
            return None;
        }
        self.about_you_now(l)
    }
}
