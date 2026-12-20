//! The dispatch queue: every goal run (one the person writes on a team's home, one a Loop
//! dispatches, one the steward passes on) waits here until fewer than `max_running_runs` goal runs are working. A queued run
//! is only its record and its `run.queued` event; its team, library, base commit and worktree are
//! taken when it starts. The queue is the queued rows in creation order, so it survives a restart.

use crate::app::App;
use crate::team::run::orchestrator::*;
use crate::team::run::store::RunsDb;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use janus_base::turn::Turns;
use janus_kernel::records::RecordsDb;
use janus_kernel::told::Happened;
use janus_library::team::Team;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Ev;
use janus_model::record::log::ev;
use janus_model::record::status::RecordStatus;
use janus_model::record::status::RunOrigin;
use janus_model::seats::Asker;
use janus_session::Member;
use janus_session::RecordSnapshot;
use janus_session::action::Refused;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What the dispatch queue keeps in memory besides its queued rows.
// @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue
#[derive(Default)]
pub(crate) struct DispatchQueue {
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
    /// Keep run `id` from other pumps until its own request has its turn (`release`).
    fn hold(&self, id: &str) {
        self.fresh.lock().unwrap().insert(id.to_string());
    }

    fn release(&self, id: &str) {
        self.fresh.lock().unwrap().remove(id);
    }

    /// Goal run `id` goes on by itself after the restart, holding its slot meanwhile.
    pub(crate) fn continue_later(&self, id: String) {
        self.continuing.lock().unwrap().insert(id);
    }

    /// Goal run `id` is working again, or waits for the person: it no longer holds a slot as one
    /// going on after the restart.
    pub(crate) fn continued(&self, id: &str) {
        self.continuing.lock().unwrap().remove(id);
    }

    /// The goal runs going on after the restart, in id order.
    pub(crate) fn continuing(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.continuing.lock().unwrap().iter().cloned().collect();
        ids.sort();
        ids
    }
}

/// Who asked for a goal run (`runs.origin` and what goes with it).
pub(crate) enum Origin {
    /// The person, on a team's home.
    User,
    /// A Loop's `dispatch`: which Loop, its key for what the run is about, where that came from.
    Loop { id: String, key: String, source: Option<String> },
    /// The steward, dispatching what the person asked of it (`steward::teams`): its
    /// key names the person's message, so one message is one run a team.
    Steward { key: String },
}

impl Origin {
    fn row(&self) -> crate::team::run::store::OriginRow<'_> {
        match self {
            Origin::User => {
                crate::team::run::store::OriginRow { origin: RunOrigin::User, loop_id: None, key: None, source: None }
            }
            Origin::Loop { id, key, source } => crate::team::run::store::OriginRow {
                origin: RunOrigin::Loop,
                loop_id: Some(id),
                key: Some(key),
                source: source.as_deref(),
            },
            Origin::Steward { key } => crate::team::run::store::OriginRow {
                origin: RunOrigin::Steward,
                loop_id: None,
                key: Some(key),
                source: None,
            },
        }
    }

    /// Who the queue entry is from in the log.
    fn actor(&self) -> Actor {
        match self {
            Origin::User => Actor::User,
            Origin::Loop { .. } => Actor::Lead,
            Origin::Steward { .. } => Actor::Steward,
        }
    }

    /// The origin as `run.queued` records it.
    fn view(&self) -> Value {
        match self {
            Origin::User => json!({ "kind": RunOrigin::User }),
            Origin::Loop { id, key, source } => {
                json!({ "kind": RunOrigin::Loop, "loop": id, "key": key, "sourceUrl": source })
            }
            Origin::Steward { key } => json!({ "kind": RunOrigin::Steward, "key": key }),
        }
    }
}

impl App {
    /// Put the person's goal on the queue of its team.
    // @project-doc docs/domains/20261031-run_lifecycle.md#create_run
    pub async fn create_run(self: &Arc<Self>, req: NewRun) -> Result<String> {
        if req.goal.trim().is_empty() && req.images.is_empty() {
            bail!("目标不能为空");
        }
        let goal = match req.goal.trim() {
            "" => "按附图完成",
            g => g,
        };
        self.enqueue(&req.team, goal, &req.images, req.token_reference, req.carry, Origin::User).await
    }

    /// Put a goal on the queue of `team`. What can be checked now is checked now (the
    /// team, its members, their agents), so whoever asked hears at once; the run starts when a
    /// slot is free, which with a free slot is right away.
    pub(crate) async fn enqueue(
        self: &Arc<Self>,
        team: &str,
        goal: &str,
        images: &[Value],
        token_reference: Option<i64>,
        carry: bool,
        origin: Origin,
    ) -> Result<String> {
        // Until this request has had its own turn at the slots, no other pump hands this run out,
        // so with a free slot it is set up before whoever asked is answered.
        let id = janus_base::util::new_id("r");
        self.queue_goal(&id, team, goal, images, token_reference, carry, origin, true)?;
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

    /// Put a goal on the queue of `team` as run `id` (the steward's, chosen before it is
    /// queued) and hand out free slots in the background: whoever asked hears at once that it is
    /// queued, not once it is set up (the steward's tools wait for no worktree).
    pub(crate) fn enqueue_now(&self, id: &str, team: &str, goal: &str, images: &[Value], origin: Origin) -> Result<()> {
        self.queue_goal(id, team, goal, images, None, false, origin, false)?;
        self.pump();
        Ok(())
    }

    /// Check what can be checked now (the team, its members, their agents) and write the queued
    /// run `id` with its first event. `hold` keeps it out of other pumps (`DispatchQueue::hold`) until the caller
    /// takes its own turn at the slots.
    #[allow(clippy::too_many_arguments)] // the goal's parts and who asked, each its own
    fn queue_goal(
        &self,
        id: &str,
        team: &str,
        goal: &str,
        images: &[Value],
        token_reference: Option<i64>,
        carry: bool,
        origin: Origin,
        hold: bool,
    ) -> Result<()> {
        let team = self.library.team(team)?;
        let (workdir, _) = self.startable_members(&team)?;
        let dirs = RecordKind::Goal.dirs(&self.k.cfg.layout, id);
        let goal_images = janus_model::attachments::save(&dirs, images).inspect_err(|_| {
            janus_base::layout::remove(&dirs.data);
        })?;
        let reference = token_reference.filter(|&n| n > 0).or(self.runs_cfg.run_token_reference).unwrap_or(0);
        let mut config = json!({ "team": team, "goalImages": goal_images, "language": self.k.language() });
        if reference > 0 {
            config["tokenReference"] = json!(reference);
        }
        if carry {
            config["carry"] = json!(true);
        }
        let first = ev(EventKind::RunQueued, origin.actor(), format!("排队：{goal}"))
            .data(json!({
                "goal": goal, "team": { "id": team.id, "name": team.name }, "images": goal_images,
                "origin": origin.view(),
            }))
            .into_event(id, LogOwner::Run);
        if hold {
            self.queue.hold(id);
        }
        let queued = self.k.db.insert_queued_run(goal, &workdir.to_string_lossy(), &config, &origin.row(), &first);
        if let Err(err) = queued {
            self.queue.release(id);
            janus_base::layout::remove(&dirs.data);
            return Err(err);
        }
        let _ = self.k.events.send(first);
        self.k.tell(Happened::Status { id, owner: LogOwner::Run, status: RecordStatus::Queued });
        Ok(())
    }

    /// The team's directory and members, when a run could start there now: the directory exists
    /// and every member's agent can run.
    fn startable_members(&self, team: &Team) -> Result<(PathBuf, Vec<Member>)> {
        let (workdir, members) = self.sessions.members_for(team)?;
        if !workdir.is_dir() {
            bail!("工作目录不存在：{}", workdir.display());
        }
        for m in &members {
            self.sessions.spec_for(&m.agent)?;
        }
        Ok((workdir, members))
    }

    /// Hand free slots to the queued runs that have waited longest. Called whenever a run's status
    /// changes and a run is paused or resumed: only starting and running goal runs that are not
    /// paused hold a slot.
    pub(crate) fn pump(&self) {
        for id in self.take_slots(None) {
            self.spawn_start(id);
        }
    }

    /// Tell the person of each queued goal run that has waited `wait_notice_after` since it last
    /// went on the queue (`run.queued` or `run.requeued`) without starting: once per spell, by the
    /// events' times, so a restart neither starts the clock again nor tells it twice. Called every
    /// minute while Janus runs; a run leaving the queue meanwhile is not told.
    pub(crate) fn watch_queue(&self) -> Result<()> {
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
                    "waitedMs": waited, "ahead": ahead, "running": running, "maxRunning": self.runs_cfg.max_running_runs.max(1),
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
        let _turn = self.queue.turns.take();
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
        // A slot is held by a starting or running goal run that is not paused, and by a run
        // continuing after a restart while it is set up again (still `interrupted` in the table).
        let continuing = self.queue.continuing();
        let held: HashSet<&str> = working
            .iter()
            .filter(|id| !self.run(id).is_some_and(|r| r.hub.st.lock().unwrap().paused()))
            .chain(&continuing)
            .map(String::as_str)
            .collect();
        let mut free = self.runs_cfg.max_running_runs.max(1).saturating_sub(held.len());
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
        let Some(app) = self.me.upgrade() else { return };
        tokio::spawn(async move { app.start_queued(&id).await });
    }

    /// Start queued run `id` now, past the slots: the person decided it should not wait.
    pub(crate) fn start_now(&self, id: &str) -> Result<(), Refused> {
        let _turn = self.queue.turns.take();
        if !self.claim(id, RecordStatus::Starting, ev(EventKind::RunStarting, Actor::User, "立即开始，不等名额"))?
        {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        self.spawn_start(id.to_string());
        Ok(())
    }

    /// Cancel queued run `id`: it never starts.
    pub(crate) fn cancel_queued(&self, id: &str) -> Result<(), Refused> {
        let _turn = self.queue.turns.take();
        if !self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, Actor::User, "取消这个排队中的任务"))?
        {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        Ok(())
    }

    /// Take a queued run off the queue before it is deleted, so it cannot start meanwhile:
    /// `false` when it just started.
    pub(crate) fn leave_queue_for_delete(&self, id: &str) -> Result<bool> {
        let _turn = self.queue.turns.take();
        self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, Actor::User, "删除这个排队中的任务"))
    }

    /// Put a goal run that never got its snapshot back on the queue, in its old place: the service
    /// stopped while it was being set up, or it could not start and the person continues it. Slots
    /// are handed out by whoever asked, when it is ready to (not during recovery).
    pub(crate) fn requeue(&self, id: &str, why: &str) -> Result<()> {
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

    /// Take the snapshot a queued run works with, from its team as it is now (members, library,
    /// base commit), make its worktree and start its lead.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_worktree
    async fn start_run(self: &Arc<Self>, id: &str) -> Result<()> {
        let row = self.k.db.record(id)?.context("任务不存在")?;
        let queued = RecordSnapshot::of(&row.snapshot)?;
        let team = self.library.team(queued.team_id().unwrap_or_default())?;
        let (workdir, members) = self.startable_members(&team)?;
        let checkout = janus_model::worktrees::Checkout::of(&workdir).await?;
        let is_git = checkout.is_some();
        let base_ref = checkout.as_ref().map(|c| c.head.clone()).unwrap_or_default();
        // A run on a git repository works in its own worktree, so runs on one repository do not
        // write over each other; one without commits yet, or outside git, works in place. The
        // worktree is of the whole repository; a team that is a folder inside it
        // (`apps/client`) has its sessions start in that folder of the worktree.
        let (workdir, worktree) = if let Some(checkout) = checkout.filter(|c| !c.head.is_empty()) {
            let top = checkout.top.clone();
            let path = self.worktree_dir(id);
            let branch = janus_model::worktrees::current_branch(&top);
            let (included, carried) = {
                let _writing = self.worktree_writes.take();
                // A start the service did not finish (it stopped) left its worktree: begin again
                // from a clean one.
                if path.exists() {
                    janus_model::worktrees::remove(
                        &top,
                        &self.worktree_root(id),
                        &self.k.cfg.layout.deleted_runs(),
                        id,
                        "HEAD",
                    )?;
                }
                let included = janus_model::worktrees::create(&top, &path, &base_ref, id)?;
                let carried = if queued.carry {
                    janus_model::worktrees::carry(&top, &path).inspect_err(|_| {
                        if let Err(err) = janus_model::worktrees::remove(
                            &top,
                            &self.worktree_root(id),
                            &self.k.cfg.layout.deleted_runs(),
                            id,
                            "HEAD",
                        ) {
                            janus_base::config::log(format!("could not take back the worktree of {id}: {err:#}"));
                        }
                    })?
                } else {
                    vec![]
                };
                (included, carried)
            };
            // The path the agents' own tools report (`/private/var/…` for `/var/…` on macOS), so
            // the files they edit resolve against it.
            let start = checkout.start_in(path.canonicalize().unwrap_or(path));
            (start, Some(WorktreeOf { repo: top, branch, included, carried }))
        } else {
            (workdir, None)
        };
        // A run that cannot start leaves no worktree behind.
        let dirs = RecordKind::Goal.dirs(&self.k.cfg.layout, id);
        if let Err(err) = self.sessions.bundle_members(&dirs, &members, queued.language) {
            if let Some(w) = &worktree {
                let kept = self.k.cfg.layout.deleted_runs();
                let _writing = self.worktree_writes.take();
                if let Err(e) = janus_model::worktrees::remove(&w.repo, &self.worktree_root(id), &kept, id, "HEAD") {
                    janus_base::config::log(format!("could not take back the worktree of {id}: {e:#}"));
                }
            }
            return Err(err);
        }
        let (goal_images, lang) = (queued.goal_images, queued.language);
        let mut config = json!({
            "members": members, "git": is_git, "baseRef": base_ref, "team": team, "goalImages": goal_images, "language": lang,
        });
        if let Some(reference) = queued.token_reference {
            config["tokenReference"] = json!(reference);
        }
        if let Some(w) = &worktree {
            config["worktree"] = json!({ "repo": w.repo, "branch": w.branch });
        }
        self.k.db.start_run(id, &workdir.to_string_lossy(), &config)?;
        let run = Arc::new(Run::new(RunRecord {
            id: id.to_string(),
            goal: row.goal.as_str().to_string(),
            workdir,
            worktree,
            members,
            git: is_git && !base_ref.is_empty(),
            base_ref,
            shared_context: team.shared_context.trim().to_string(),
            goal_images,
            lang,
            last_seq: self.k.db.max_seq(id)?,
            status: RecordStatus::Starting,
            asker: Asker::Schedule,
            app: self.me.clone(),
        }));
        self.runs.insert(run.clone());
        self.launch(run, Phase::Start);
        Ok(())
    }
}
