//! The dispatch queue: every goal run (one the person writes on a team's home, one a Loop
//! dispatches, one the steward passes on) waits here until fewer than `max_running_runs` goal runs are working. A queued run
//! is only its record and its `run.queued` event; its team, library, base commit and worktree are
//! taken when it starts. The queue is the queued rows in creation order, so it survives a restart.
// @project-doc docs/domains/20261031-run_lifecycle.md#dispatch_queue

use crate::agent::acp::seats::Asker;
use crate::agent::action::Refused;
use crate::agent::record::LogOwner;
use crate::agent::record::RecordKind;
use crate::agent::record::status::RecordStatus;
use crate::agent::run::model::status::RunOrigin;
use crate::agent::run::orchestrator::*;
use crate::agent::session::events::EventKind;
use crate::agent::session::failed_event;
use crate::app::App;
use crate::base::turn::Turns;
use crate::team::Team;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What the dispatch queue keeps in memory besides its queued rows.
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
    fn row(&self) -> crate::store::db::OriginRow<'_> {
        match self {
            Origin::User => {
                crate::store::db::OriginRow { origin: RunOrigin::User, loop_id: None, key: None, source: None }
            }
            Origin::Loop { id, key, source } => crate::store::db::OriginRow {
                origin: RunOrigin::Loop,
                loop_id: Some(id),
                key: Some(key),
                source: source.as_deref(),
            },
            Origin::Steward { key } => {
                crate::store::db::OriginRow { origin: RunOrigin::Steward, loop_id: None, key: Some(key), source: None }
            }
        }
    }

    /// Who the queue entry is from in the log.
    fn actor(&self) -> &'static str {
        match self {
            Origin::User => "user",
            Origin::Loop { .. } => "lead",
            Origin::Steward { .. } => "steward",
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
    // @project-doc docs/domains/20261031-run_lifecycle.md#create_run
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
        let id = self.queue_goal(team, goal, images, token_reference, carry, origin, true)?;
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

    /// Put a goal on the queue of `team` and hand out free slots in the background: whoever
    /// asked hears at once that it is queued, not once it is set up (the steward's tools wait
    /// for no worktree).
    pub(crate) fn enqueue_now(&self, team: &str, goal: &str, images: &[Value], origin: Origin) -> Result<String> {
        let id = self.queue_goal(team, goal, images, None, false, origin, false)?;
        self.pump();
        Ok(id)
    }

    /// Check what can be checked now (the team, its members, their agents) and write the queued
    /// run with its first event. `hold` keeps it out of other pumps (`DispatchQueue::hold`) until the caller
    /// takes its own turn at the slots.
    #[allow(clippy::too_many_arguments)] // the goal's parts and who asked, each its own
    fn queue_goal(
        &self,
        team: &str,
        goal: &str,
        images: &[Value],
        token_reference: Option<i64>,
        carry: bool,
        origin: Origin,
        hold: bool,
    ) -> Result<String> {
        let team = self.team(team)?;
        let (workdir, _) = self.startable_members(&team)?;
        // Unique even for runs created in the same millisecond (side by side, as the e2e test does).
        let id = crate::base::util::new_id("r");
        let dirs = self.cfg.layout.record(RecordKind::Goal, &id);
        let goal_images = crate::attachments::save(&dirs, images).inspect_err(|_| {
            crate::base::layout::remove(&dirs.data);
        })?;
        let reference = token_reference.filter(|&n| n > 0).or(self.cfg.run_token_reference).unwrap_or(0);
        let mut config = json!({ "team": team, "goalImages": goal_images, "language": self.language() });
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
            .into_event(&id, LogOwner::Run);
        if hold {
            self.queue.hold(&id);
        }
        let queued = self.db.insert_queued_run(goal, &workdir.to_string_lossy(), &config, &origin.row(), &first);
        if let Err(err) = queued {
            self.queue.release(&id);
            crate::base::layout::remove(&dirs.data);
            return Err(err);
        }
        let _ = self.tx.send(first);
        self.record_changed(&id, RecordStatus::Queued);
        Ok(id)
    }

    /// The team's directory and members, when a run could start there now: the directory exists
    /// and every member's agent can run.
    fn startable_members(&self, team: &Team) -> Result<(PathBuf, Vec<Member>)> {
        let (workdir, members) = self.members_for(team)?;
        if !workdir.is_dir() {
            bail!("工作目录不存在：{}", workdir.display());
        }
        for m in &members {
            self.spec_for(&m.agent)?;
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

    /// The queued runs that get the free slots, oldest first, each taken off the queue (`starting`,
    /// `run.starting`) so no other pump hands it out again. A run still being queued by its own
    /// request is left to that request (`own`). Nothing is handed out when the slots cannot be
    /// counted.
    fn take_slots(&self, own: Option<&str>) -> Vec<String> {
        let _turn = self.queue.turns.take();
        let counted = self.db.queued_runs().and_then(|q| Ok((q, self.db.working_goal_runs()?)));
        let (queued, working) = match counted {
            Ok(c) => c,
            Err(err) => {
                crate::base::config::log(format!("could not read the dispatch queue: {err:#}"));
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
            match self.claim(&id, RecordStatus::Starting, ev(EventKind::RunStarting, "janus", "有了名额，开始准备"))
            {
                Ok(true) => {
                    free -= 1;
                    starting.push(id);
                }
                Ok(false) => {}
                Err(err) => crate::base::config::log(format!("could not take {id} off the queue: {err:#}")),
            }
        }
        starting
    }

    /// Take queued run `id` off the queue into `to`, recording `e` with it: `false` when it was no
    /// longer queued. The event and the new status reach the app.
    fn claim(&self, id: &str, to: RecordStatus, e: Ev) -> Result<bool> {
        let Some(event) = self.db.leave_queue(id, to, e.into_event(id, LogOwner::Run))? else { return Ok(false) };
        let _ = self.tx.send(event);
        self.record_changed(id, to);
        // A queued run cancelled before it started also ends a Loop's dispatch.
        self.dispatch_ended(id, to);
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
        if !self.claim(id, RecordStatus::Starting, ev(EventKind::RunStarting, "user", "立即开始，不等名额"))? {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        self.spawn_start(id.to_string());
        Ok(())
    }

    /// Cancel queued run `id`: it never starts.
    pub(crate) fn cancel_queued(&self, id: &str) -> Result<(), Refused> {
        let _turn = self.queue.turns.take();
        if !self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, "user", "取消这个排队中的任务"))?
        {
            return Err(Refused::Conflict(anyhow::anyhow!("这个任务已经不在排队了")));
        }
        Ok(())
    }

    /// Take a queued run off the queue before it is deleted, so it cannot start meanwhile:
    /// `false` when it just started.
    pub(crate) fn leave_queue_for_delete(&self, id: &str) -> Result<bool> {
        let _turn = self.queue.turns.take();
        self.claim(id, RecordStatus::Cancelled, ev(EventKind::RunCancelled, "user", "删除这个排队中的任务"))
    }

    /// Put a goal run that never got its snapshot back on the queue, in its old place: the service
    /// stopped while it was being set up, or it could not start and the person continues it. Slots
    /// are handed out by whoever asked, when it is ready to (not during recovery).
    pub(crate) fn requeue(&self, id: &str, why: &str) -> Result<()> {
        self.record(id, ev(EventKind::RunRequeued, "janus", why))?;
        self.db.set_run_status(id, RecordStatus::Queued)?;
        self.record_changed(id, RecordStatus::Queued);
        Ok(())
    }

    /// A run left the queue to start: set it up as it is now, or record why it cannot start.
    async fn start_queued(self: &Arc<Self>, id: &str) {
        if let Err(err) = self.start_run(id).await {
            crate::base::config::logged(
                self.record(
                    id,
                    failed_event(crate::agent::record::status::RecordFailure::NotStarted, &format!("{err:#}")),
                ),
                "recording that a run could not start",
            );
            if let Err(err) = self.set_stored_status(id, RecordStatus::Failed) {
                crate::base::config::log(format!("run {id} could not start nor be marked failed: {err:#}"));
            }
        }
    }

    /// Take the snapshot a queued run works with, from its team as it is now (members, library,
    /// base commit), make its worktree and start its lead.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_model
    async fn start_run(self: &Arc<Self>, id: &str) -> Result<()> {
        let row = self.db.record(id)?.context("任务不存在")?;
        let queued = &row.snapshot;
        let team = self.team(queued["team"]["id"].as_str().unwrap_or(""))?;
        let (workdir, members) = self.startable_members(&team)?;
        let checkout = crate::agent::run::model::worktrees::Checkout::of(&workdir).await?;
        let is_git = checkout.is_some();
        let base_ref = checkout.as_ref().map(|c| c.head.clone()).unwrap_or_default();
        // A run on a git repository works in its own worktree, so runs on one repository do not
        // write over each other; one without commits yet, or outside git, works in place. The
        // worktree is of the whole repository; a team that is a folder inside it
        // (`apps/client`) has its sessions start in that folder of the worktree.
        let (workdir, worktree) = if let Some(checkout) = checkout.filter(|c| !c.head.is_empty()) {
            let top = checkout.top.clone();
            let path = self.worktree_dir(id);
            let branch = crate::agent::run::model::worktrees::current_branch(&top);
            let (included, carried) = {
                let _writing = self.worktree_writes.take();
                // A start the service did not finish (it stopped) left its worktree: begin again
                // from a clean one.
                if path.exists() {
                    crate::agent::run::model::worktrees::remove(
                        &top,
                        &self.worktree_root(id),
                        &self.cfg.layout.deleted_runs(),
                        id,
                    )?;
                }
                let included = crate::agent::run::model::worktrees::create(&top, &path, &base_ref, id)?;
                let carried = if queued["carry"] == true {
                    crate::agent::run::model::worktrees::carry(&top, &path).inspect_err(|_| {
                        if let Err(err) = crate::agent::run::model::worktrees::remove(
                            &top,
                            &self.worktree_root(id),
                            &self.cfg.layout.deleted_runs(),
                            id,
                        ) {
                            crate::base::config::log(format!("could not take back the worktree of {id}: {err:#}"));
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
        let dirs = self.cfg.layout.record(RecordKind::Goal, id);
        if let Err(err) = self.bundle_members(&dirs, &members, crate::base::lang::Lang::of_snapshot(queued)) {
            if let Some(w) = &worktree {
                let kept = self.cfg.layout.deleted_runs();
                let _writing = self.worktree_writes.take();
                if let Err(e) = crate::agent::run::model::worktrees::remove(&w.repo, &self.worktree_root(id), &kept, id)
                {
                    crate::base::config::log(format!("could not take back the worktree of {id}: {e:#}"));
                }
            }
            return Err(err);
        }
        let goal_images = queued["goalImages"].as_array().cloned().unwrap_or_default();
        let lang = crate::base::lang::Lang::of_snapshot(queued);
        let mut config = json!({
            "members": members, "git": is_git, "baseRef": base_ref, "team": team, "goalImages": goal_images, "language": lang,
        });
        if let Some(reference) = queued.get("tokenReference") {
            config["tokenReference"] = reference.clone();
        }
        if let Some(w) = &worktree {
            config["worktree"] = json!({ "repo": w.repo, "branch": w.branch });
        }
        self.db.start_run(id, &workdir.to_string_lossy(), &config)?;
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
            last_seq: self.db.max_seq(id)?,
            status: RecordStatus::Starting,
            asker: Asker::Schedule,
        }));
        self.runs.insert(run.clone());
        self.launch(run, Phase::Start);
        Ok(())
    }
}
