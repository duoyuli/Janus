//! The dispatch queue: every goal run (one the person writes on a project's home, one a Loop
//! dispatches, one the steward passes on) waits here until fewer than `max_running_runs` goal runs are working. A queued run
//! is only its record and its `run.queued` event; its project, library, base commit and where it works are
//! taken when it starts. The queue is the queued rows in creation order, so it survives a restart.

use crate::Runs;
use crate::orchestrator::*;
use crate::store::RunsDb;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::turn::Turns;
use janus_kernel::records::RecordsDb;
use janus_kernel::told::Happened;
use janus_library::preset::Crew;
use janus_library::project::Project;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Ev;
use janus_model::record::log::ev;
use janus_model::record::status::{RecordStatus, RunOrigin};
use janus_model::run::origin::{NewGoal, Origin};
use janus_model::seats::Asker;
use janus_model::who::{Team, Who};
use janus_model::worktrees::{self, StartedBy};
use janus_session::action::Refused;
use janus_session::{DirectSnap, ProjectOf, RecordSnapshot, TeamOf};
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the dispatch queue keeps in memory besides its queued rows.
// @project-doc docs/domains/20261223-runs.md#queue
#[derive(Default)]
pub struct DispatchQueue {
    /// Held while slots are handed out or a queued run leaves the queue, so a run is started,
    /// cancelled or deleted once.
    turns: Turns,
    /// Runs whose own create request has not yet had its turn at the slots; no other pump hands
    /// them out meanwhile, so that request can wait for its run to be set up.
    fresh: Mutex<HashSet<String>>,
    /// Goal runs a restart broke off that go on by themselves once the service listens
    /// (`continue_after_restart`). Until each is working again it holds its slot, so the queue
    /// does not hand that slot to a newer run first.
    continuing: Mutex<HashSet<String>>,
}

impl DispatchQueue {
    /// The turn at the queue: no run leaves it while it is held.
    pub fn turn(&self) -> std::sync::MutexGuard<'_, ()> {
        self.turns.take()
    }

    /// Keep run `id` from other pumps until its own request has its turn (`release`).
    fn hold(&self, id: &str) {
        self.fresh.lock().unwrap().insert(id.to_string());
    }

    fn release(&self, id: &str) {
        self.fresh.lock().unwrap().remove(id);
    }

    /// Goal run `id` goes on by itself after the restart, holding its slot meanwhile.
    pub fn continue_later(&self, id: String) {
        self.continuing.lock().unwrap().insert(id);
    }

    /// Goal run `id` is working again, or waits for the person: it no longer holds a slot as one
    /// going on after the restart.
    pub fn continued(&self, id: &str) {
        self.continuing.lock().unwrap().remove(id);
    }

    /// The goal runs going on after the restart, in id order.
    pub fn continuing(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.continuing.lock().unwrap().iter().cloned().collect();
        ids.sort();
        ids
    }
}

impl Runs {
    /// Put a goal on the queue of its project. What can be checked now is checked now (the
    /// project, the team's members, their agents), so whoever asked hears at once; the run starts
    /// when a slot is free, which with a free slot is right away.
    pub async fn enqueue(self: &Arc<Self>, goal: NewGoal) -> Result<String> {
        // Until this request has had its own turn at the slots, no other pump hands this run out,
        // so with a free slot it is set up before whoever asked is answered.
        let id = janus_base::util::new_id("r");
        self.queue_goal(&id, goal, true)?;
        let mine = self.take_slots(Some(&id)).into_iter().fold(false, |mine, other| {
            if other == id {
                return true;
            }
            self.spawn_start(other);
            mine
        });
        self.queue.release(&id);
        if mine {
            self.start_queued(&id).await;
        } else {
            // A slot freed while it was held back goes to it (or an older run) now.
            self.pump();
        }
        Ok(id)
    }

    /// Put a goal on the queue of its project as run `id` (the steward's, chosen before it is
    /// queued) and hand out free slots in the background: whoever asked hears at once that it is
    /// queued, not once it is set up (the steward's tools wait for no worktree).
    pub fn enqueue_now(&self, id: &str, goal: NewGoal) -> Result<()> {
        self.queue_goal(id, goal, false)?;
        self.pump();
        Ok(())
    }

    /// Check what can be checked now (the project, the team's members, their agents) and write the
    /// queued run `id` with its first event. `hold` keeps it out of other pumps
    /// (`DispatchQueue::hold`) until the caller takes its own turn at the slots.
    fn queue_goal(&self, id: &str, new: NewGoal, hold: bool) -> Result<()> {
        let project = self.library.project(&new.project)?;
        // Who a Loop hands its finds to was checked when it was set, and stays whoever that was.
        let who = match (&new.who, &new.origin) {
            (Who::Team(team), Origin::Loop { .. }) => Who::Team(self.library.checked_team(team, |_| true)?),
            (who, _) => self.library.checked_who(who)?,
        };
        let workdir = self.project_dir(&project)?;
        let lang = self.k.language();
        let mut members = self.sessions.startable_members(&self.team_of(&who)?, lang)?;
        self.sessions.swap_agents(&mut members, &new.swap, LogOwner::Run)?;
        let origin = &new.origin;
        let goal = match new.goal.trim() {
            "" if new.images.is_empty() => bail!("目标不能为空"),
            "" => "按附图完成",
            goal => goal,
        };
        let dirs = RecordKind::Goal.dirs(&self.k.cfg.layout, id);
        let goal_images = janus_model::attachments::save(&dirs, &new.images).inspect_err(|_| {
            janus_base::layout::remove(&dirs.data);
        })?;
        let reference = new.token_reference.filter(|&n| n > 0).or(self.cfg.run_token_reference).unwrap_or(0);
        let mut config = json!({
            "project": ProjectOf::of(&project), "who": who, "goalImages": goal_images, "language": lang,
        });
        if reference > 0 {
            config["tokenReference"] = json!(reference);
        }
        if new.carry {
            config["carry"] = json!(true);
        }
        if !new.swap.is_empty() {
            config["swap"] = json!(new.swap);
        }
        let first = ev(EventKind::RunQueued, origin.actor(), format!("排队：{goal}"))
            .data(json!({
                "goal": goal, "project": { "id": project.id, "name": project.name }, "images": goal_images,
                "origin": origin.view(),
            }))
            .into_event(id, LogOwner::Run);
        if hold {
            self.queue.hold(id);
        }
        let queued = self.k.db.insert_queued_run(goal, &workdir.written(), &config, &origin_row(origin), &first);
        if let Err(err) = queued {
            self.queue.release(id);
            janus_base::layout::remove(&dirs.data);
            return Err(err);
        }
        let _ = self.k.events.send(first);
        self.k.tell(Happened::Status { id, owner: LogOwner::Run, status: RecordStatus::Queued });
        Ok(())
    }

    /// The people of team `who` as they are now; one person is not a team, their work is a chat.
    fn team_of(&self, who: &Who) -> Result<Team> {
        match self.library.crew(who)? {
            Crew::Team(team) => Ok(team),
            Crew::One(one) => bail!("「{}」是一个人：选一个团队，或者直接和它对话", self.library.person(&one)?.name),
        }
    }

    /// What `team` is called: the preset it was made from, and whether other people are in it.
    pub(crate) fn team_called(&self, team: &Team) -> Result<TeamOf> {
        let named = team.preset.as_deref().map(|p| self.library.find_preset(p)).transpose()?.flatten();
        Ok(TeamOf {
            changed: named.as_ref().is_some_and(|p| !p.team().same_people(team)),
            name: named.map(|p| p.name).unwrap_or_default(),
        })
    }

    /// The project's folder, when it is there.
    pub(crate) fn project_dir(&self, project: &Project) -> Result<PathBuf> {
        let dir = PathBuf::from(&project.path);
        if !dir.is_dir() {
            bail!("工作目录不存在：{}", dir.display());
        }
        Ok(dir)
    }

    /// Hand free slots to the queued runs that have waited longest. Called whenever a run's status
    /// changes and a run is paused or resumed: only starting and running goal runs that are not
    /// paused hold a slot.
    pub fn pump(&self) {
        for id in self.take_slots(None) {
            self.spawn_start(id);
        }
    }

    /// Tell the person of each queued goal run that has waited `wait_notice_after` since it last
    /// went on the queue (`run.queued` or `run.requeued`) without starting: once per spell, by the
    /// events' times, so a restart neither starts the clock again nor tells it twice. Called every
    /// minute while Janus runs; a run leaving the queue meanwhile is not told.
    pub fn watch_queue(&self) -> Result<()> {
        let after = self.sessions.cfg.wait_notice_after.as_millis() as i64;
        let queued = self.k.db.queued_runs()?;
        if queued.is_empty() {
            return Ok(());
        }
        let running = self.k.db.working_goal_runs()?.len();
        let kinds = [EventKind::RunQueued, EventKind::RunRequeued, EventKind::RunQueueWaited];
        for (ahead, id) in queued.iter().enumerate() {
            let events = self.k.db.events_of_kinds(id, &kinds)?;
            let Some(since) = events.iter().rev().find(|e| e.kind() != EventKind::RunQueueWaited) else { continue };
            let waited = janus_base::util::now_ms() - since.ts;
            if waited < after || events.last().is_some_and(|e| e.kind() == EventKind::RunQueueWaited) {
                continue;
            }
            let text = format!("排队已 {}，还没开始", janus_base::text::span(waited, janus_base::lang::Lang::Zh));
            let e = ev(EventKind::RunQueueWaited, Actor::Janus, text)
                .to(Actor::User)
                .data(json!({
                    "waitedMs": waited, "ahead": ahead, "running": running, "maxRunning": self.cfg.max_running_runs.max(1),
                }))
                .into_event(id, LogOwner::Run);
            if let Some(e) = self.k.db.note_queued(id, e)? {
                let _ = self.k.events.send(e);
            }
        }
        Ok(())
    }

    /// The queued runs that get the free slots, oldest first, each taken off the queue (`starting`,
    /// `run.starting`) so no other pump hands it out again. A run still being queued by its own
    /// request is left to that request (`own`). Nothing is handed out when the slots cannot be
    /// counted.
    fn take_slots(&self, own: Option<&str>) -> Vec<String> {
        let _turn = self.queue.turn();
        let counted = self.k.db.queued_runs().and_then(|q| Ok((q, self.k.db.working_goal_runs()?)));
        let (queued, working) = match counted {
            Ok(c) => c,
            Err(err) => {
                janus_base::config::log(format!("could not read the dispatch queue: {err:#}"));
                return vec![];
            }
        };
        if queued.is_empty() {
            return vec![];
        }
        // A slot is held by a starting or running goal run that is not paused or stopped whole for
        // its lead's quota, and by a run
        // continuing after a restart while it is set up again (still `interrupted` in the table).
        let continuing = self.queue.continuing();
        let held: HashSet<&str> = working
            .iter()
            .filter(|id| {
                !self.run(id).is_some_and(|r| {
                    let st = r.hub.st.lock().unwrap();
                    st.paused() || r.lead_out_of_quota(&st)
                })
            })
            .chain(&continuing)
            .map(String::as_str)
            .collect();
        let mut free = self.cfg.max_running_runs.max(1).saturating_sub(held.len());
        let fresh = self.queue.fresh.lock().unwrap().clone();
        let mut starting = vec![];
        for id in queued {
            if free == 0 {
                break;
            }
            if fresh.contains(&id) && own != Some(id.as_str()) {
                continue;
            }
            match self.claim(
                &id,
                RecordStatus::Starting,
                ev(EventKind::RunStarting, Actor::Janus, "有了名额，开始准备"),
            ) {
                Ok(true) => {
                    free -= 1;
                    starting.push(id);
                }
                Ok(false) => {}
                Err(err) => janus_base::config::log(format!("could not take {id} off the queue: {err:#}")),
            }
        }
        starting
    }

    /// Take queued run `id` off the queue into `to`, recording `e` with it: `false` when it was no
    /// longer queued. The event and the new status reach the app.
    fn claim(&self, id: &str, to: RecordStatus, e: Ev) -> Result<bool> {
        let Some(event) = self.k.db.leave_queue(id, to, e.into_event(id, LogOwner::Run))? else { return Ok(false) };
        let _ = self.k.events.send(event);
        // A queued run cancelled before it started also ends a Loop's dispatch.
        self.k.tell(Happened::Status { id, owner: LogOwner::Run, status: to });
        Ok(true)
    }

    /// Start a run that left the queue, in the background.
    fn spawn_start(&self, id: String) {
        let Some(runs) = self.me.upgrade() else { return };
        tokio::spawn(async move { runs.start_queued(&id).await });
    }

    /// Start queued run `id` now, past the slots: the person decided it should not wait.
    pub fn start_now(&self, id: &str) -> Result<(), Refused> {
        let _turn = self.queue.turn();
        if !self.claim(id, RecordStatus::Starting, ev(EventKind::RunStarting, Actor::User, "立即开始，不等名额"))?
        {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        self.spawn_start(id.to_string());
        Ok(())
    }

    /// Cancel queued run `id`: it never starts.
    pub fn cancel_queued(&self, id: &str) -> Result<(), Refused> {
        let _turn = self.queue.turn();
        if !self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, Actor::User, "取消这个排队中的任务"))?
        {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        Ok(())
    }

    /// Take a queued run off the queue before it is deleted, so it cannot start meanwhile:
    /// `false` when it just started.
    pub fn leave_queue_for_delete(&self, id: &str) -> Result<bool> {
        let _turn = self.queue.turn();
        self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, Actor::User, "删除这个排队中的任务"))
    }

    /// Put a goal run that never got its snapshot back on the queue, in its old place: the service
    /// stopped while it was being set up, or it could not start and the person continues it. Slots
    /// are handed out by whoever asked, when it is ready to (not during recovery).
    pub fn requeue(&self, id: &str, why: &str) -> Result<()> {
        self.sessions.record(id, ev(EventKind::RunRequeued, Actor::Janus, why))?;
        self.k.db.set_run_status(id, RecordStatus::Queued)?;
        self.k.tell(Happened::Status { id, owner: LogOwner::Run, status: RecordStatus::Queued });
        Ok(())
    }

    /// A run left the queue to start: set it up as it is now, or record why it cannot start.
    async fn start_queued(self: &Arc<Self>, id: &str) {
        if let Err(err) = self.start_run(id).await {
            janus_base::config::logged(
                self.sessions
                    .record(id, janus_model::record::status::RecordFailure::NotStarted.event(&format!("{err:#}"))),
                "recording that a run could not start",
            );
            if let Err(err) = self.set_stored_status(id, RecordStatus::Failed) {
                janus_base::config::log(format!("run {id} could not start nor be marked failed: {err:#}"));
            }
        }
    }

    /// Take the snapshot a queued run works with, from its project and team as they are now (members,
    /// library, base commit), judge where it works (`worktrees::judge`), make its worktree if it gets one
    /// and start its lead.
    async fn start_run(self: &Arc<Self>, id: &str) -> Result<()> {
        let row = self.k.db.record(id)?.context("任务不存在")?;
        let queued = RecordSnapshot::of(&row.snapshot)?;
        let project = self.library.project(queued.project_id().unwrap_or_default())?;
        let who = queued.who.as_ref().context("没有记下这个任务交给哪个团队，请选好团队重新发起")?;
        let team = self.team_of(who)?;
        let (workdir, mut members) =
            (self.project_dir(&project)?, self.sessions.startable_members(&team, queued.language)?);
        if let (Some(lead), Some(picks)) = (members.first_mut(), queued.lead_picks) {
            (lead.model, lead.effort) = (picks.model, picks.effort);
        }
        // An Agent picked when it was queued may not do any more: then its members start on their
        // own, and wait for the person if that one is still out of quota.
        janus_base::config::logged(
            self.sessions.swap_agents(&mut members, &queued.swap, LogOwner::Run),
            "starting on the Agents picked in place of ones out of quota",
        );
        // Before the worktree, which takes a while: the library may change meanwhile, and a run whose
        // skills cannot be copied leaves no worktree behind.
        let dirs = RecordKind::Goal.dirs(&self.k.cfg.layout, id);
        self.sessions.bundle_members(&dirs, &members, queued.language)?;
        let by = match self.k.db.latest_event(id, EventKind::RunCrew)? {
            Some(_) => StartedBy::Chat,
            None if row.origin == RunOrigin::Loop || row.origin == RunOrigin::Chat => StartedBy::Dispatch,
            None => StartedBy::Person,
        };
        // Held until it is on record where the run works: of two that start at once, the second finds
        // the first in the folder. The repository is read after that: the run before may have been
        // committing until now, and this one starts from what it left.
        // @project-doc docs/decisions/20261228-where_work_happens.md#where
        let writing = self.worktree_writes.take();
        let checkout = worktrees::Checkout::of(&workdir)?;
        let is_git = checkout.is_some();
        let (mut base_ref, mut branch) =
            checkout.as_ref().map(|c| (c.head.clone(), c.branch.clone())).unwrap_or_default();
        let other = checkout.as_ref().and_then(|c| self.at_work_there(&c.top, id));
        let placed = worktrees::judge(checkout.as_ref(), by, other)?;
        // A worktree is of the whole repository; a project that is a folder inside it (`apps/client`)
        // has its sessions start in that folder of the worktree.
        let (workdir, worktree, direct) = match checkout {
            Some(checkout) if placed.in_copy() => {
                let top = checkout.top.clone();
                let path = self.worktree_dir(id);
                let (included, carried) = match &queued.worktree {
                    // The chat it was worked in this copy: it goes on from what is there.
                    Some(copy) => {
                        (base_ref, branch) = (queued.base_ref.clone(), copy.branch.clone());
                        let from = [copy.made_from(&base_ref), &base_ref];
                        worktrees::again(&copy.repo, &self.worktree_root(id), &from, id)?;
                        (vec![], copy.carried.clone().unwrap_or_default().files)
                    }
                    None => self.make_worktree(id, &top, &base_ref, queued.carry)?,
                };
                // The path the agents' own tools report (`/private/var/…` for `/var/…` on macOS), so
                // the files they edit resolve against it.
                let start = checkout.start_in(path.real_path().unwrap_or(path));
                (start, Some(WorktreeOf { repo: top, branch, included, carried }), None)
            }
            Some(checkout) if placed.commits_there() => {
                let branch = branch.context("没有检出分支")?;
                (workdir, None, Some(DirectSnap { repo: checkout.top, branch }))
            }
            _ => (workdir, None, None),
        };
        let (goal_images, lang) = (queued.goal_images, queued.language);
        let mut config = json!({
            "members": members, "git": is_git, "baseRef": base_ref, "project": ProjectOf::of(&project), "who": queued.who,
            "team": self.team_called(&team)?, "goalImages": goal_images, "language": lang,
        });
        if let Some(reference) = queued.token_reference {
            config["tokenReference"] = json!(reference);
        }
        if let Some(w) = &worktree {
            config["worktree"] = json!({ "repo": w.repo, "branch": w.branch });
        }
        if let Some(d) = &direct {
            config["direct"] = json!(d);
        }
        self.k.db.start_run(id, &workdir.written(), &config)?;
        drop(writing);
        let direct = direct.map(Direct::new);
        let tree = self.tree_of(id, &workdir, worktree.as_ref(), direct.as_ref());
        let run = Arc::new(Run::new(RunRecord {
            id: id.to_string(),
            goal: row.goal.as_str().to_string(),
            workdir,
            worktree,
            direct,
            placed: Some(placed),
            tree,
            members,
            git: is_git && !base_ref.is_empty(),
            base_ref,
            shared_context: project.shared_context.trim().to_string(),
            goal_images,
            lang,
            last_seq: self.k.db.max_seq(id)?,
            status: RecordStatus::Starting,
            asker: Asker::Schedule,
            runs: self.me.clone(),
        }));
        self.restore_waiting(&run, &self.k.db.events(id, 0)?);
        self.registry.insert(run.clone());
        self.launch(run, Phase::Start);
        Ok(())
    }

    /// Make run `id`'s worktree of the repository at `top` from `base`, with the person's uncommitted
    /// changes when they `carry` them: the ignored files brought along, and the changes carried. The
    /// caller holds `worktree_writes`.
    fn make_worktree(&self, id: &str, top: &Path, base: &str, carry: bool) -> Result<(Vec<String>, Vec<String>)> {
        let (path, root) = (self.worktree_dir(id), self.worktree_root(id));
        let take_back = || worktrees::remove(top, &root, &self.k.cfg.layout.deleted_runs(), id, "HEAD");
        // A start the service did not finish (it stopped) left its worktree: begin again from a clean
        // one.
        if path.exists() {
            take_back()?;
        }
        let included = worktrees::create(top, &path, base, id)?;
        if !carry {
            return Ok((included, vec![]));
        }
        let carried = worktrees::carry(top, &path).inspect_err(|_| {
            if let Err(err) = take_back() {
                janus_base::config::log(format!("could not take back the worktree of {id}: {err:#}"));
            }
        })?;
        Ok((included, carried))
    }
}

/// The columns of `runs` that say who asked for it.
fn origin_row(origin: &Origin) -> crate::store::OriginRow<'_> {
    let row = crate::store::OriginRow { origin: origin.kind(), loop_id: None, key: None, source: None, chat_id: None };
    match origin {
        Origin::User => row,
        Origin::Loop { id, key, source } => {
            crate::store::OriginRow { loop_id: Some(id), key: Some(key), source: source.as_deref(), ..row }
        }
        Origin::Steward { key } => crate::store::OriginRow { key: Some(key), ..row },
        Origin::Chat { id } => crate::store::OriginRow { chat_id: Some(id), ..row },
    }
}
