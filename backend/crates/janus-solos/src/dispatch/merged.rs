//! Work handed out whose result is on its branch by now. No tool says so: an Agent's is told from git when
//! its copy is looked at (`crate::solo::copy`), a team's by its run's own log. Whoever handed it out has it in
//! its log too (`work.merged`), for the person to read there; it starts no turn.

use crate::Solos;
use crate::solo::copy::ChatCopy;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::short_sha;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::loops::LoopDef;
use janus_model::dispatch::{Merged, MergedBy, WorkMerged};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::worktrees::found_on;
use janus_session::row_title;
use serde::Deserialize;
use serde_json::json;

/// When a copy is looked at, which tells who may have brought what it had to the branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// A turn of whoever handed the work out is about to begin: it was not them.
    BeforeTurn,
    /// Such a turn is over, and it was looked at before: it was them.
    AfterTurn,
    /// Any other time: it was them when they are in a turn.
    AnyTime,
}

impl Solos {
    /// The session that has in its log what `row`, handed out, comes to: the chat, or the one its Loop has
    /// now. `None` once that is gone, or when nobody handed it out.
    pub(crate) fn place_of(&self, row: &RecordRow) -> Result<Option<String>> {
        let place = match row.origin.loop_id() {
            Some(id) => self.k.db.get::<LoopDef>(id)?.map(|def| def.solo),
            None => row.origin.chat_id().map(str::to_owned),
        };
        let Some(place) = place else { return Ok(None) };
        Ok(self.k.db.record(&place)?.map(|r| r.id))
    }

    /// Nothing is left in `copy`, chat `row`'s, that the branch does not have: say where it is, unless it was
    /// thrown away.
    // @project-doc docs/domains/20261120-chats.md#dispatching
    pub(crate) fn chat_merged(&self, row: &RecordRow, copy: &ChatCopy, look: Look) -> Result<()> {
        let (Some(place), Some(branch)) = (self.place_of(row)?, &copy.snap.branch) else { return Ok(()) };
        let last = self.told_merged(&place, &row.id)?.into_iter().rfind(|m| m.branch == *branch);
        let since = last.map_or_else(|| copy.base.clone(), |m| m.result);
        let Some(there) = found_on(&copy.snap.repo, &self.copy_root(&row.id), branch, &since)? else {
            return Ok(());
        };
        let theirs = match look {
            Look::BeforeTurn => false,
            Look::AfterTurn => true,
            Look::AnyTime => self.solo(&place).is_some_and(|s| s.hub.st.lock().unwrap().main.in_turn()),
        };
        let them = if row.origin.loop_id().is_some() { MergedBy::Loop } else { MergedBy::Chat };
        let there = Merged {
            branch: there.branch,
            result: there.result,
            onto: Some(there.onto),
            files: Some(there.files),
            commits: Some(there.commits),
            mixed: there.mixed,
            merge_commit: there.merge_commit,
            by: theirs.then_some(them),
            why: String::new(),
        };
        self.tell_merged(&place, row, there)
    }

    /// A team's run that was handed out says in `e` (`run.merged`) that its result is on a branch.
    pub(super) fn run_merged(&self, e: &Event) -> Result<()> {
        let Some(row) = self.k.db.record(&e.record_id)? else { return Ok(()) };
        let there = e.data.as_ref().and_then(|d| Merged::deserialize(d).ok()).filter(|m| !m.branch.is_empty());
        let (Some(place), Some(there)) = (self.place_of(&row)?, there) else { return Ok(()) };
        self.tell_merged(&place, &row, there)
    }

    fn tell_merged(&self, place: &str, row: &RecordRow, there: Merged) -> Result<()> {
        let who = match there.by {
            Some(MergedBy::Chat | MergedBy::Loop) => Actor::Lead,
            _ => Actor::Janus,
        };
        let (title, branch, at) = (row_title(row, Lang::Zh), &there.branch, short_sha(&there.result));
        let line = format!("「{title}」的结果在分支 {branch} 上了（提交 {at}）");
        let data = json!(WorkMerged { id: row.id.clone(), there });
        self.sessions.note(&self.registry, place, ev(EventKind::WorkMerged, who, line).data(data))?;
        Ok(())
    }

    /// What `place` has in its log of where the results of record `id` went.
    fn told_merged(&self, place: &str, id: &str) -> Result<Vec<Merged>> {
        let told = self.k.db.events_of_kinds(place, &[EventKind::WorkMerged])?;
        let told = told.into_iter().filter_map(|e| WorkMerged::deserialize(e.data?).ok());
        Ok(told.filter(|m| m.id == id).map(|m| m.there).collect())
    }
}
