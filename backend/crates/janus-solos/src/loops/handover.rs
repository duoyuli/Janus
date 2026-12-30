//! Who does what a Loop is for: the project's liaison, as it is set up when the Loop wakes. A session is told
//! how it works, and given its tools, when it opens, so one opened before the liaison was set up another
//! way is finished and the next wake opens a new one, which is told what was said before.

use crate::Solos;
use anyhow::{Context, Result};
use janus_agents::Agent;
use janus_base::lang::Lang;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::employee::history::store::EmployeeHistoryDb;
use janus_library::loops::LoopDef;
use janus_library::{Resource, ResourceKind};
use janus_model::loops::{HandedOver, HandedOverFor, Retuned, WatcherSetting};
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::One;
use janus_session::converse::last_lead_session;
use janus_session::{Member, RecordSnapshot};
use serde_json::json;
use std::collections::BTreeSet;

impl Solos {
    /// Whether the session of Loop `def` is to open again before what comes next: who watches, how
    /// they are set up, or what they have from the library changed since it opened. One who cannot be set up any more counts too: it is
    /// refused when it opens, not gone on with as it was.
    pub(super) fn watcher_outdated(&self, def: &LoopDef) -> Result<bool> {
        let row = self.k.db.record(&def.solo)?.context("值班的会话不存在")?;
        Ok(self.watcher_now(&row).map_or(true, |now| now.is_some_and(|n| n.what != What::Same)))
    }

    /// The session of Loop `def`, `row`'s, is about to open: with the one who watches as they are set
    /// up now and what the library has for them. Changed only in what the Agent takes up in a loaded
    /// session, it goes on; else a new one is told what was said before.
    // @project-doc docs/domains/20261121-loops.md#watcher_settings
    pub(super) fn follow_watcher(&self, def: &LoopDef, row: &mut RecordRow) -> Result<()> {
        let Some(Now { by, member, what }) = self.watcher_now(row)? else { return Ok(()) };
        let name = member.name.clone();
        let profile = member.kind.profile();
        let takes_up = |s: &WatcherSetting| match s {
            // Going back to the Agent's own choice is not something a session is told.
            WatcherSetting::Model => profile.loads_with_options && !member.model.is_empty(),
            WatcherSetting::Effort => profile.loads_with_options && !member.effort.is_empty(),
            // Nor that there is no skill any more.
            WatcherSetting::Skills => {
                profile.loads_new_skills && member.resources.iter().any(|i| i.kind() == ResourceKind::Skill)
            }
            WatcherSetting::Servers => profile.loads_new_servers,
            WatcherSetting::Agent
            | WatcherSetting::Session
            | WatcherSetting::Instructions
            | WatcherSetting::AgentPrompt => false,
        };
        let goes_on = |changed: &[WatcherSetting]| changed.iter().all(takes_up);
        let said = match what {
            What::Same => None,
            What::SomeoneElse => Some(HandedOver { by, name, why: HandedOverFor::Watcher }.event()),
            // No session to go on in or to leave: the first one opens with them.
            What::Changed(_) if last_lead_session(&self.k.db.events(&def.solo, 0)?).is_none() => None,
            What::Changed(changed) if goes_on(&changed) => Some(Retuned { by, name, changed }.event()),
            What::Changed(changed) => Some(HandedOver { by, name, why: HandedOverFor::Settings(changed) }.event()),
        };
        self.bundle_watcher(row, &member)?;
        // Said first: that is what the session opens by (`last_lead_session`). Were Janus to stop
        // before the snapshot has the member, they are found changed once more; the other way round
        // the old session would go on, with what they were told before.
        if let Some(said) = said {
            self.sessions.record(&def.solo, said)?;
        }
        self.keep_watcher(row, member)
    }

    /// Who watches now, when that is not whom a Loop's session, `row`'s, was set up with, any
    /// more; None when nothing about how they work, or in the library, changed since. Compared with the digital employee
    /// as the one set up was made from it, not with that one itself: an Agent out of quota put it on its
    /// stand-in, which the person did not set and which stays until they change something.
    fn watcher_now(&self, row: &RecordRow) -> Result<Option<Now>> {
        let (was, lang) = (stored_watcher(row)?, Lang::of_snapshot(&row.snapshot));
        let person = self.watcher(lang)?;
        let same_one = was.employee == person.id;
        let as_set_up = same_one
            && match was.employee_version {
                Some(v) => self.k.db.employee_at(&person.id, v)?.is_some_and(|then| then.works_as(&person)),
                // From before versions were kept: only what it is now tells.
                None => false,
            };
        // Its own Agent, or the stand-in it is on; one deleted since leaves it with its own.
        let on = self.k.db.get::<Agent>(&was.agent)?.filter(|_| as_set_up);
        let library = self.library.items()?;
        let member = if on.as_ref().is_some_and(|agent| agent.prompt == was.prompt) {
            if library == was.resources {
                return Ok(None);
            }
            Member { resources: library, ..was.clone() }
        } else {
            let member = self.sessions.employee_member(&person, &library, true)?;
            match on.filter(|agent| agent.id != member.agent) {
                Some(stand_in) => self.sessions.member_on(&member, &stand_in.id)?,
                None => member,
            }
        };
        let what = match self.changed(&was, &member) {
            _ if !same_one => What::SomeoneElse,
            changed if changed.is_empty() => What::Same,
            changed => What::Changed(changed),
        };
        if what != What::Same {
            self.sessions.spec_for(&member.agent)?;
        }
        Ok(Some(Now { by: One::Employee(person.id), member, what }))
    }

    /// What of how `was` works is another way in `now`. A skill is what its files are; a server is
    /// which one it is and what it is called: how it runs, the router reads from the library each
    /// time it starts, in an open session too.
    fn changed(&self, was: &Member, now: &Member) -> Vec<WatcherSetting> {
        let given = |m: &Member, kind: ResourceKind| -> BTreeSet<(String, String, String)> {
            let files = |i: &Resource| if kind == ResourceKind::Skill { i.revision.clone() } else { String::new() };
            let (items, _) = self.sessions.items_given(m, true);
            items.iter().filter(|i| i.kind() == kind).map(|i| (i.id.clone(), i.name.clone(), files(i))).collect()
        };
        let differs = |s: &WatcherSetting| match s {
            WatcherSetting::Agent => was.agent != now.agent,
            WatcherSetting::Model => was.model != now.model,
            WatcherSetting::Effort => was.effort != now.effort,
            WatcherSetting::Session => was.session != now.session,
            WatcherSetting::Instructions => was.employee_prompt != now.employee_prompt,
            // Another Agent brings its own.
            WatcherSetting::AgentPrompt => was.agent == now.agent && was.prompt != now.prompt,
            WatcherSetting::Skills => given(was, ResourceKind::Skill) != given(now, ResourceKind::Skill),
            WatcherSetting::Servers => given(was, ResourceKind::Mcp) != given(now, ResourceKind::Mcp),
        };
        WatcherSetting::ALL.iter().copied().filter(differs).collect()
    }

    /// Bundle the skills of `member`, who is to watch in Loop session `row`.
    fn bundle_watcher(&self, row: &RecordRow, member: &Member) -> Result<()> {
        let lang = RecordSnapshot::of(&row.snapshot)?.language;
        let dirs = RecordKind::Solo(SoloKind::Loop).dirs(&self.k.cfg.layout, &row.id);
        self.sessions.bundle_members(&dirs, std::slice::from_ref(member), lang).map(drop)
    }

    /// `member` is who watches in Loop session `row` from now on: in its snapshot.
    fn keep_watcher(&self, row: &mut RecordRow, member: Member) -> Result<()> {
        row.snapshot["members"] = json!([member]);
        self.k.db.set_solo_snapshot(&row.id, &row.snapshot)
    }
}

/// Who watches a Loop now (`Solos::watcher_now`), and what that changes.
struct Now {
    by: One,
    member: Member,
    what: What,
}

#[derive(PartialEq, Eq)]
enum What {
    /// Someone else watches.
    SomeoneElse,
    Changed(Vec<WatcherSetting>),
    /// They were saved, and work as before.
    Same,
}

/// The one member of Loop session `row`.
fn stored_watcher(row: &RecordRow) -> Result<Member> {
    let members = RecordSnapshot::of(&row.snapshot)?.members.unwrap_or_default();
    members.into_iter().next().context("值班的会话没有成员")
}
