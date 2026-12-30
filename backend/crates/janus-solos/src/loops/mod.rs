//! Project Loops: a prompt and a schedule, watched by one person, a digital employee or an Agent
//! itself (`LoopDef.by`). Each time a Loop wakes (its schedule, a time it asked for, the person, an
//! answer to its question) its session gets one turn: it looks, judges, answers what a sentence
//! answers and hands what changes things to whom it hands work to (`LoopDef.to`): a team, as a goal
//! run, one person, as a chat (`dispatch`, `chats`), or nobody, when it only tells the person. A
//! Loop's session is a Solo of kind `loop` (one member, like a chat); when it next wakes is recorded
//! as `loop.scheduled` events, and held in memory only as a clock.

use crate::Solos;
use crate::solo::Solo;
use crate::solo::kind::KindHooks;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::text::clip;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_kernel::Change;
use janus_kernel::auto::{Place, Work};
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_kernel::when::Try;
use janus_library::loops::{LoopDef, LoopState};
use janus_model::loops::{ChatEnd, WakeReason};
use janus_model::record::Actor;
use janus_model::record::SoloKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, Event, ev};
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind};
use janus_model::seats::Asker;
use janus_model::session::SessionKey;
use janus_model::session::first_asked::Returned;
use janus_model::tools::MemoryAccess;
use janus_model::who::{One, Who};
use janus_session::SendTo;
use janus_session::Sender;
use janus_session::Steer;
use janus_session::action::Refused;
use janus_session::converse::Next;
use janus_store::ConfigKind;
use jiff::tz::TimeZone;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;
use tokio::sync::Notify;

mod chats;
mod dispatch;
mod handover;
mod input;
mod log;
mod prompt;
mod tools;
pub mod words;

pub use input::LoopInput;
pub use tools::LoopTool;

use prompt::{WakeNews, wake_prompt};

/// When a Loop wakes by itself next, and why.
type Clocked = (i64, WakeReason);

/// The longest the clock sleeps (ms): its wait stands still while the Mac sleeps, so a time that
/// came meanwhile is found within this once it is awake.
const LOOK_EVERY_MS: i64 = 60_000;

/// How long the turn before a wake gets for its last steps, when who watches was changed: a wake that
/// waited behind another begins as that one's turn ends. A longer one is the person talking to it.
const TURN_ENDS: Duration = Duration::from_secs(1);

/// What `next_wake` may ask for, in seconds.
const NEXT_WAKE_RANGE: std::ops::RangeInclusive<i64> = 60..=24 * 60 * 60;

wire_enum! {
    /// What a Loop is doing now (`status.phase` of its view).
    pub enum LoopPhase {
        Paused = "paused",
        /// Its session is at work on a wake.
        Awake = "awake",
        /// Its last wake ended in `loop.failed`.
        Failed = "failed",
        Sleeping = "sleeping",
    }
}

/// Each Loop's clock, in memory: rebuilt from the events when the service starts.
#[derive(Default)]
pub struct LoopClock {
    pub(crate) timers: StdMutex<HashMap<String, Timer>>,
    /// Rung when a timer changes, so the clock sleeps until the new earliest one.
    bell: Notify,
    /// Held while a Loop's settings change (made, edited, paused, named, deleted), so two changes
    /// do not overwrite each other and a late edit does not bring back a deleted Loop.
    edits: tokio::sync::Mutex<()>,
}

#[derive(Default)]
pub(crate) struct Timer {
    /// When it wakes by itself next, and why.
    next: Option<Clocked>,
    /// Why it is to wake, while that waits for its place among what Janus does on its own
    /// (`janus_kernel::auto`).
    waiting: Option<WakeReason>,
    /// What it is to wake for on its own, from when that is due until the wake begins (`Wake::tried`).
    due: Option<Try>,
    /// The wake in progress, from the moment it is taken until its turn has settled.
    pub(crate) wake: Option<Wake>,
    /// The place of a wake the person did not ask for, until it ends or waits on them.
    place: Option<Place>,
    /// A wake that came while it was awake: it wakes again once that wake ends (more are merged,
    /// `WakeReason::merge`).
    pending: Option<WakeReason>,
}

impl Timer {
    /// Let the wake in progress go, and its place with it.
    fn free(&mut self) {
        (self.wake, self.place) = (None, None);
    }
}

/// A time the Loop asked for (`next_wake`) that has not come yet.
fn asked(t: &Timer) -> Option<i64> {
    t.next.filter(|n| n.1 == WakeReason::Chosen).map(|n| n.0)
}

/// What one wake needs to settle when its turn ends.
#[derive(Clone, Default)]
pub(crate) struct Wake {
    /// Why it woke; `None` while its clock is only held (`hold_wakes`).
    reason: Option<WakeReason>,
    /// The message that woke it (its id) and the `loop.woke` before it: the turn that took the
    /// message in is the wake's, so a turn the person started does not end it. `None` until sent.
    msg: Option<String>,
    woke: i64,
    /// What Janus began it for on its own, until that is on record (`loop.woke`, or `loop.failed`
    /// when it did not come to that); none when only the person asked.
    tried: Option<Try>,
    /// Where its changes are seen: its worktree's root (or the project's directory outside git).
    workdir: PathBuf,
    /// The commit its worktree was moved to for this wake; `None` outside git.
    base: Option<String>,
    /// Files already changed there when the wake began (its worktree was not moved because the
    /// person was talking to it); `None` outside git, where changes cannot be seen.
    dirty_before: Option<HashSet<String>>,
    /// What `next_wake` asked for in this turn, in seconds after it ends.
    chosen_secs: Option<i64>,
}

/// Where a Loop works for a wake (`Solos::loop_place`).
struct LoopPlace {
    /// The directory its session starts in.
    workdir: PathBuf,
    /// Its worktree's root, the repository and the commit and branch (if any) the worktree is on;
    /// `None` outside git, where it works in the project's directory.
    copy: Option<(PathBuf, PathBuf, String, Option<String>)>,
}

/// When Loop `def` wakes by itself next after `now`: its schedule in `zone`, or `chosen` (a time it
/// asked for) if that comes first. Nothing while it is paused.
fn next_wake(def: &LoopDef, now: i64, chosen: Option<i64>, zone: &TimeZone) -> Option<Clocked> {
    if def.state == LoopState::Paused {
        return None;
    }
    let scheduled = def.schedule.as_ref().and_then(|s| s.next_after(now, zone)).map(|t| (t, WakeReason::Timer));
    match (scheduled, chosen) {
        (Some(s), Some(c)) if c >= s.0 => Some(s),
        (_, Some(c)) => Some((c, WakeReason::Chosen)),
        (s, None) => s,
    }
}

impl Solos {
    pub fn loop_def(&self, id: &str) -> Result<LoopDef> {
        self.k.db.get::<LoopDef>(id)?.with_context(|| format!("值班 {id} 不存在"))
    }

    /// The Loop whose session run `run_id` is.
    pub fn loop_of(&self, run_id: &str) -> Option<LoopDef> {
        self.k.db.list::<LoopDef>().ok()?.into_iter().find(|d| d.solo == run_id)
    }

    /// Whether Loop `def` is awake now: not paused, with a wake under way.
    pub fn loop_awake(&self, def: &LoopDef) -> bool {
        def.state != LoopState::Paused && self.loop_at_work(def)
    }

    /// When Loop `def` wakes next by itself (ms), if its clock is set.
    pub(crate) fn next_wake_at(&self, def: &LoopDef) -> Option<i64> {
        self.loops.timers.lock().unwrap().get(&def.id).and_then(|t| t.next).map(|(at, _)| at)
    }

    /// Whether a wake of Loop `def` waits for its place.
    fn loop_waiting(&self, def: &LoopDef) -> bool {
        self.loops.timers.lock().unwrap().get(&def.id).is_some_and(|t| t.waiting.is_some())
    }

    /// Whether a wake of Loop `def` is under way, paused or not.
    fn loop_at_work(&self, def: &LoopDef) -> bool {
        self.loops.timers.lock().unwrap().get(&def.id).is_some_and(|t| t.wake.is_some())
    }

    /// Every Loop (of one project), with what it is doing now.
    pub fn loops(&self, project: Option<&str>) -> Result<Vec<Value>> {
        let mut out = vec![];
        for def in self.k.db.list::<LoopDef>()? {
            if project.is_none_or(|id| id == def.project) {
                out.push(self.loop_view(&def)?);
            }
        }
        by_attention(&mut out);
        Ok(out)
    }

    /// A Loop as the app shows it: its settings, and what it is doing derived from its clock and
    /// its session's events. It failed when its last wake ended in `loop.failed`.
    pub fn loop_view(&self, def: &LoopDef) -> Result<Value> {
        let next = self.loops.timers.lock().unwrap().get(&def.id).and_then(|t| t.next);
        // A time it asked for says why.
        let asked = match next {
            Some((_, WakeReason::Chosen)) => self
                .k
                .db
                .latest_event(&def.solo, EventKind::LoopNextWake)?
                .and_then(|e| e.data?["reason"].as_str().map(str::to_owned)),
            _ => None,
        };
        let woke = self.k.db.latest_event(&def.solo, EventKind::LoopWoke)?;
        let slept = self.k.db.latest_event(&def.solo, EventKind::LoopSlept)?;
        let failed = self.k.db.latest_event(&def.solo, EventKind::LoopFailed)?;
        let last_wake = woke.as_ref().map_or(0, |e| e.seq).max(slept.as_ref().map_or(0, |e| e.seq));
        let phase = match (def.state, self.loop_awake(def), failed.as_ref().is_some_and(|f| f.seq > last_wake)) {
            (LoopState::Paused, _, _) => LoopPhase::Paused,
            (_, true, _) => LoopPhase::Awake,
            (_, _, true) => LoopPhase::Failed,
            _ => LoopPhase::Sleeping,
        };
        let mut view = serde_json::to_value(def)?;
        view["title"] = json!(def.title());
        // Who watches, as its picture is drawn.
        let face = self.library.face(&def.by, self.k.language());
        view["byName"] = json!(face.name);
        view["byPerson"] = json!(face);
        view["day"] = json!(self.loop_day(def, next)?);
        view["status"] = json!({
            "phase": phase.as_str(),
            "waiting": self.loop_waiting(def),
            "nextWakeAt": next.map(|n| n.0),
            "nextWakeReason": next.map(|n| n.1),
            "nextWakeWhy": asked,
            "lastWokeAt": woke.as_ref().map(|e| e.ts),
            "wakes": woke.as_ref().and_then(|e| e.data.as_ref()?["n"].as_i64()).unwrap_or(0),
            "lastSummary": slept.as_ref().and_then(|e| e.data.as_ref()?["summary"].as_str().map(str::to_owned)),
            // Whether it can notice files it changed (only in a git repository); unknown before it woke.
            "watchesFiles": woke.as_ref().and_then(|e| e.data.as_ref()?["watchesFiles"].as_bool()),
            "dispatched": self.k.db.dispatched_counts(&def.id)?,
        });
        Ok(view)
    }

    /// Loop `view` (`loop_view`) as the clients show it, written in `lang` (`words::shown`), with who
    /// gets what it finds: `toName`, and `toText` with that it is handed to them.
    pub fn loop_shown(&self, mut view: Value, lang: Lang) -> Value {
        let to: Option<Who> = serde_json::from_value(view["to"].clone()).unwrap_or_default();
        let by: Option<One> = serde_json::from_value(view["by"].clone()).ok();
        let (name, text) = match &to {
            None => {
                let only = lang.pick("只告诉我", "Only tells me").to_string();
                (only.clone(), only)
            }
            Some(to) if to.one().is_some() && to.one() == by => {
                let own = lang.pick("值班的人自己开一个", "The one who watches, in a chat").to_string();
                (own.clone(), own)
            }
            Some(to) => {
                let name = self.library.who_name(to, lang).unwrap_or_default();
                let text = tr!(lang, "交给 {name}", "Goes to {name}");
                (name, text)
            }
        };
        view["toName"] = json!(name);
        view["toText"] = json!(text);
        words::shown(view, lang, &self.k.clock())
    }

    /// A new Loop in project `project_id`. Its session, the one who watches', opens the first time it
    /// wakes; `wakeNow` wakes it at once, otherwise its schedule says when.
    pub async fn create_loop(self: &Arc<Self>, project_id: &str, input: LoopInput) -> Result<Value> {
        let project = self.library.project(project_id)?;
        let wake_now = input.wake_now;
        let input::Checked { name, by, prompt, schedule, to } = self.checked_loop(input, None)?;
        let watcher = self.library.person(&by)?;
        let member = self.single_member(&watcher)?;
        let workdir = PathBuf::from(&project.path);
        if !workdir.is_dir() {
            bail!("工作目录不存在：{}", workdir.display());
        }
        let id = janus_base::util::new_id("l");
        let run_id = janus_base::util::new_id("r");
        let def = LoopDef {
            id: id.clone(),
            project: project_id.into(),
            name,
            by,
            prompt,
            schedule,
            to,
            state: LoopState::Active,
            solo: run_id.clone(),
        };
        let title = def.title();
        let config = json!({ "project": { "id": project.id, "name": project.name } });
        // Its session lives in the project's directory; it opens the first time the Loop wakes.
        self.new_solo((SoloKind::Loop, RecordOrigin::User), &run_id, member, workdir.clone(), &title, config)?;
        self.sessions.record(
            &run_id,
            ev(EventKind::RunCreated, Actor::User, format!("新建值班：{title}")).data(json!({
                "kind": RecordKind::Solo(SoloKind::Loop), "workdir": workdir, "git": false, "loop": { "id": id, "name": title },
                "employee": { "id": watcher.id, "name": watcher.name },
            })),
        )?;
        {
            let _edits = self.loops.edits.lock().await;
            self.library.save_loop(None, &def, || Ok(()))?;
        }
        // Its project may have been deleted meanwhile, after it listed its Loops to delete.
        if self.library.project(project_id).is_err() {
            self.delete_loop(&id).await?;
            bail!("项目 {project_id} 已经删除");
        }
        if wake_now {
            self.wake_loop_later(&id, WakeReason::Manual);
        } else {
            self.set_timer(&def, next_wake(&def, now_ms(), None, &self.k.time_zone()));
        }
        self.loop_view(&def)
    }

    /// Change a Loop. A time it asked for stays. Its session goes on, unless someone else watches or
    /// what it dispatches changed (`hand_over`).
    pub async fn update_loop(self: &Arc<Self>, id: &str, input: LoopInput) -> Result<Value> {
        if input.wake_now {
            bail!("wakeNow 只在新建时用：现在开工用 POST /api/loops/{id}/wake");
        }
        let _edits = self.loops.edits.lock().await;
        let was = self.loop_def(id)?;
        let input::Checked { name, by, prompt, schedule, to } = self.checked_loop(input, Some(&was))?;
        let def = LoopDef { name, by, prompt, schedule, to, ..was.clone() };
        let schedule_changed = def.schedule != was.schedule;
        if def.by != was.by || def.dispatches() != was.dispatches() {
            self.hand_over(&was, &def).await?;
        } else {
            self.library.save_loop(Some(&was), &def, || Ok(()))?;
        }
        self.k.db.set_solo_title(&def.solo, &def.title())?;
        self.k.tell(Happened::Relisted(&def.solo));
        if schedule_changed && def.state == LoopState::Active {
            // A time of the old schedule that came and still waits for its place is gone with it.
            self.withdraw_wake(id, |why| matches!(why, WakeReason::Timer | WakeReason::Chosen));
            let kept = self.loops.timers.lock().unwrap().get(id).and_then(asked);
            self.set_timer(&def, next_wake(&def, now_ms(), kept, &self.k.time_zone()));
        }
        self.loop_view(&def)
    }

    /// Stop a Loop's clock, or start it again from now. A paused Loop still wakes when the person
    /// asks it to (or answers it).
    pub async fn pause_loop(&self, id: &str, pause: bool) -> Result<Value> {
        let _edits = self.loops.edits.lock().await;
        let was = self.loop_def(id)?;
        let def = LoopDef { state: if pause { LoopState::Paused } else { LoopState::Active }, ..was.clone() };
        self.library.save_loop(Some(&was), &def, || Ok(()))?;
        janus_base::config::logged(
            self.sessions.note(
                &self.registry,
                &def.solo,
                ev(
                    if pause { EventKind::LoopPaused } else { EventKind::LoopResumed },
                    Actor::User,
                    if pause { "暂停值班" } else { "继续值班" },
                ),
            ),
            "recording a Loop's pause",
        );
        if pause {
            self.give_back_all(&def.solo, Returned::Paused);
            self.withdraw_wake(id, |_| true);
            if let Some(t) = self.loops.timers.lock().unwrap().get_mut(id) {
                t.due = None;
            }
        }
        self.set_timer(&def, next_wake(&def, now_ms(), None, &self.k.time_zone()));
        self.loop_view(&def)
    }

    /// Take Loop `id`'s wake that waits for its place out of the line, when `which` picks why it
    /// was to wake: what it was due for.
    fn withdraw_wake(&self, id: &str, which: impl Fn(WakeReason) -> bool) -> Option<Try> {
        let mut timers = self.loops.timers.lock().unwrap();
        let t = timers.get_mut(id).filter(|t| t.waiting.is_some_and(which))?;
        t.waiting = None;
        self.k.auto.withdraw(|w| matches!(w, Work::LoopWake { id: of, .. } if of == id));
        t.due.take()
    }

    /// Delete a Loop with its session and everything recorded there. The runs it dispatched stay:
    /// they are the person's work now. Its clock stops first; the Loop goes last, once its session
    /// is gone, so a delete that failed half way can be tried again.
    pub async fn delete_loop(self: &Arc<Self>, id: &str) -> Result<()> {
        let def = self.loop_def(id)?;
        self.withdraw_wake(id, |_| true);
        self.loops.timers.lock().unwrap().remove(id);
        {
            // The agent works in the worktree: it stops first, and nothing opens the session meanwhile.
            let _solos = self.registry.revival(&def.solo).await;
            self.sessions.take_out(&self.registry, &def.solo).await;
            self.drop_loop_worktree(&def).await?;
        }
        match self.delete_solo(&def.solo).await {
            Ok(_) | Err(Refused::NotFound) => {}
            Err(Refused::Conflict(m)) => bail!(m),
            Err(Refused::Invalid(e)) => return Err(e),
        }
        let _edits = self.loops.edits.lock().await;
        self.k.db.delete_config(ConfigKind::Loop, id)?;
        let _ = self.k.changes.send(Change::Loop(id.to_string()));
        Ok(())
    }

    /// Set when Loop `def` wakes by itself next, and record it (`loop.scheduled`): the clock comes
    /// back from these records after a restart.
    fn set_timer(&self, def: &LoopDef, next: Option<Clocked>) {
        self.loops.timers.lock().unwrap().entry(def.id.clone()).or_default().next = next;
        self.record_next(def, next);
        self.loops.bell.notify_one();
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
    }

    /// End the wake in progress with `said` (`loop.slept` or `loop.failed`): its clock is set to
    /// `next` (given the time it asked for that has not come yet) and the wake is freed before
    /// `said` is on record, in one hold of the clock. Whoever reads the Loop on that event finds it
    /// no longer awake, and a wake that comes meanwhile starts after it. The wake that waited
    /// behind this one, if one did.
    fn end_wake(
        &self,
        def: &LoopDef,
        next: impl FnOnce(Option<i64>) -> Option<Clocked>,
        said: Ev,
    ) -> Option<WakeReason> {
        let pending = {
            let mut timers = self.loops.timers.lock().unwrap();
            let t = timers.entry(def.id.clone()).or_default();
            let next = next(asked(t));
            t.free();
            t.next = next;
            let pending = t.pending.take();
            janus_base::config::logged(
                self.sessions.note(&self.registry, &def.solo, said),
                "recording that a Loop's wake ended",
            );
            self.record_next(def, next);
            pending
        };
        self.loops.bell.notify_one();
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        pending
    }

    /// Record when Loop `def` wakes by itself next (`loop.scheduled`).
    fn record_next(&self, def: &LoopDef, next: Option<Clocked>) {
        janus_base::config::logged(
            self.sessions.note(
                &self.registry,
                &def.solo,
                ev(EventKind::LoopScheduled, Actor::Janus, "排好下次开工")
                    .data(json!({ "until": next.map(|n| n.0), "reason": next.map(|n| n.1) })),
            ),
            "recording a Loop's next wake",
        );
    }

    /// Work out every active Loop's next wake again, as when Janus's time zone changes: a time it
    /// asked for stays; one awake gets its next time when this wake ends, from the new zone too, and
    /// one waiting for its place when it wakes.
    pub fn reschedule_loops(&self) {
        let Ok(defs) = self.k.db.list::<LoopDef>() else { return };
        let zone = self.k.time_zone();
        for def in defs.into_iter().filter(|d| d.state == LoopState::Active) {
            let (busy, kept) = {
                let timers = self.loops.timers.lock().unwrap();
                let t = timers.get(&def.id);
                (t.is_some_and(|t| t.wake.is_some() || t.waiting.is_some()), t.and_then(asked))
            };
            if !busy {
                self.set_timer(&def, next_wake(&def, now_ms(), kept, &zone));
            }
        }
    }

    /// Wake Loop `id` now, paused or not, as the person asks: from its page, or through their
    /// steward. Its definition; an error when there is no such Loop.
    pub fn wake_loop_now(&self, id: &str) -> Result<LoopDef> {
        let def = self.loop_def(id)?;
        self.wake_loop_later(id, WakeReason::Manual);
        Ok(def)
    }

    /// Wake Loop `id` in the background.
    pub fn wake_loop_later(&self, id: &str, reason: WakeReason) {
        let Some(solos) = self.me.upgrade() else { return };
        let id = id.to_string();
        tokio::spawn(async move {
            if let Err(err) = solos.wake_loop(&id, reason).await {
                janus_base::config::log(format!("Loop {id} could not wake: {err:#}"));
            }
        });
    }

    /// One wake: its session gets one turn with the Loop's prompt, after the turn the person may be
    /// having with it. A wake that comes while it is awake waits for that wake to end, and several
    /// such are one; a paused Loop only wakes when the person asks or answers. One the person did not
    /// ask for waits for its place among what Janus does on its own first. The wake lasts until
    /// its turn ends (`loop_turn_ended`) or its session does (`loop_session_ended`).
    // @project-doc docs/domains/20261121-loops.md#waking
    pub async fn wake_loop(self: &Arc<Self>, id: &str, reason: WakeReason) -> Result<()> {
        let mut def = self.loop_def(id)?;
        if def.state == LoopState::Paused && !reason.by_person() {
            return Ok(());
        }
        let mut withdrawn = None;
        let place = if reason.by_person() {
            // The person does not wait, and what waited comes with this wake.
            withdrawn = self.withdraw_wake(id, |_| true);
            None
        } else {
            let Some(place) = self.wait_for_place(&def, reason).await else { return Ok(()) };
            // It may have been changed while it waited.
            def = self.loop_def(id)?;
            Some(place)
        };
        let zone = self.k.time_zone();
        let reason = {
            let mut timers = self.loops.timers.lock().unwrap();
            let t = timers.entry(id.to_string()).or_default();
            // Why it wakes, with what came while it waited; nothing when it was paused or its
            // schedule changed just as its turn came.
            let reason = match place {
                Some(_) => match t.waiting.take() {
                    Some(reason) => reason,
                    None => return Ok(()),
                },
                None => reason,
            };
            t.due = t.due.take().or(withdrawn);
            if t.wake.is_some() {
                t.pending = Some(WakeReason::merge(t.pending, reason));
                return Ok(());
            }
            // What was due comes with the person's wake, so that is a try at it too.
            let due = t.due.take().or_else(|| {
                let now = now_ms();
                (!reason.by_person()).then_some(Try { slot: now, at: now, made_up: false })
            });
            let tried = due.map(|due| self.k.opening.begins(due));
            t.wake = Some(Wake { reason: Some(reason), tried, ..Wake::default() });
            t.place = place;
            // Its schedule goes on while it is awake: a time that comes meanwhile wakes it again
            // once this wake ends. A time it asked for stays until it comes.
            t.next = next_wake(&def, now_ms(), asked(t), &zone);
            reason
        };
        self.loops.bell.notify_one();
        let _ = self.k.changes.send(Change::Loop(id.to_string()));
        let woke = async {
            // Who watches may have been changed since: an open session closes, and opens below with them
            // as they are now.
            self.close_outdated(&def.solo, SoloKind::Loop, TURN_ENDS).await?;
            let project = self.library.project(&def.project)?;
            let place = self.loop_place(&def, Path::new(&project.path))?;
            self.follow_project(&def, &place.workdir).await?;
            let (seen_at, base) = match &place.copy {
                Some((root, _, commit, _)) => (root.clone(), Some(commit.clone())),
                None => (place.workdir.clone(), None),
            };
            let dirty: Option<HashSet<String>> = base
                .as_ref()
                .and_then(|b| janus_model::worktrees::changed_since(&seen_at, b))
                .map(|f| f.into_iter().collect());
            let woke = self.k.db.latest_event(&def.solo, EventKind::LoopWoke)?;
            let n = woke.as_ref().and_then(|e| e.data.as_ref()?["n"].as_i64()).unwrap_or(0) + 1;
            let since = self.k.db.latest_event(&def.solo, EventKind::LoopSlept)?.map(|e| e.ts);
            // Its session opens again when it is closed (a restart, the first wake, parked while
            // it slept): like a chat, from its log. A timer's wake waits for a seat as a schedule.
            let asker = if reason.by_person() { Asker::Person } else { Asker::Schedule };
            let run = self.resume_solo_by(&def.solo, asker).await?;
            let mut data = json!({ "reason": reason, "n": n, "since": since, "watchesFiles": dirty.is_some() });
            let mut next = None;
            if let Some(t) = self.loops.timers.lock().unwrap().get_mut(id) {
                next = t.next;
                if let Some(w) = t.wake.as_mut() {
                    w.workdir = seen_at;
                    w.base = base;
                    w.dirty_before = dirty.clone();
                    note_try(&mut data, w.tried.take());
                }
            }
            let woke = ev(EventKind::LoopWoke, Actor::Janus, format!("第 {n} 次开工")).data(data);
            let seq = self.sessions.emit(&run, woke);
            // Whoever read the Loop when it was taken awake, above, found no wake on record yet.
            let _ = self.k.changes.send(Change::Loop(id.to_string()));
            // Its next time is on record from here on: Janus stopped now, this wake is known as the
            // one cut off, not taken for a time that has yet to be woken for.
            self.record_next(&def, next);
            // The answers and the dispatched runs that ended since the last wake that went through
            // (`loop.slept`); what comes later goes in the next wake. A wake that broke off may
            // never have reached the agent, or a new session forgot it: its share comes again (D7).
            let last = self.last_finished_wake(&def.solo)?;
            // The stall watch follows the wake's turn, as it follows the lead's goal.
            self.sessions.watch_session(&run, &SessionKey::Lead, 0);
            self.watch_wake(&run, id);
            let text = wake_prompt(&def, &self.wake_news(&def, last, seq, run.hub.lang)?, run.hub.lang);
            let m = self.sessions.post_message(&run, Sender::Janus, "lead", "", &text, &[]);
            if let Some(w) = self.loops.timers.lock().unwrap().get_mut(id).and_then(|t| t.wake.as_mut()) {
                w.msg = Some(m.id.clone());
                w.woke = seq;
            }
            self.sessions.send_steer(&run, SendTo::LEAD, Steer::Message(m))
        }
        .await;
        if let Err(err) = woke {
            self.wake_failed(&def, &format!("{err:#}"));
            return Err(err);
        }
        Ok(())
    }

    /// Wait for the place of a wake of Loop `def` for `reason` among what Janus does on its own; it
    /// stays `waiting` until the wake is taken. None when it does not wake for this: it waits
    /// already or is awake (`reason` is merged with that), or was taken out of the line.
    async fn wait_for_place(&self, def: &LoopDef, reason: WakeReason) -> Option<Place> {
        let waiting = {
            let mut timers = self.loops.timers.lock().unwrap();
            let t = timers.entry(def.id.clone()).or_default();
            if t.wake.is_some() {
                t.pending = Some(WakeReason::merge(t.pending, reason));
                return None;
            }
            if t.waiting.is_some() {
                t.waiting = Some(WakeReason::merge(t.waiting, reason));
                return None;
            }
            let waiting = self.k.queue_auto(Work::LoopWake { id: def.id.clone(), project: def.project.clone() })?;
            t.waiting = Some(reason);
            waiting
        };
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        waiting.turn().await
    }

    /// Where Loop `def` works for a wake, made ready. In a git repository with commits: its own
    /// worktree (`work/loops/<run>`, detached, the same path every time so its open session keeps
    /// its directory), moved to the commit the project has checked out now. What it changed there
    /// before goes (that wake's end reported it), unless the person is talking to it right now:
    /// then it stays as it is for this wake. A project that is a folder of the repository starts
    /// in that folder of the worktree. Outside git: the project's directory itself.
    // @project-doc docs/domains/20261121-loops.md#loop_worktree
    fn loop_place(&self, def: &LoopDef, project: &Path) -> Result<LoopPlace> {
        let writing = self.worktree_writes.take();
        // Read once it has its turn: a run may have been committing there until now.
        let Some(checkout) = janus_model::worktrees::Checkout::of(project)?.filter(|c| !c.head.is_empty()) else {
            return Ok(LoopPlace { workdir: project.to_path_buf(), copy: None });
        };
        let (top, head) = (checkout.top.clone(), checkout.head.clone());
        let path = RecordKind::Solo(SoloKind::Loop).dirs(&self.k.cfg.layout, &def.solo).work;
        let talking = self.solo(&def.solo).is_some_and(|r| r.hub.st.lock().unwrap().main.in_turn());
        // Its project may be another repository now: its old worktree goes first.
        if path.exists() && janus_model::worktrees::repo_of(&path).is_none_or(|r| !same_dir(&r, &top)) {
            let old = janus_model::worktrees::repo_of(&path).unwrap_or_default();
            janus_model::worktrees::remove(&old, &path, &self.k.cfg.layout.deleted_runs(), &def.solo, "HEAD")?;
        }
        if !janus_model::worktrees::ensure(&top, &path, &head, &def.solo)? && !talking {
            janus_model::worktrees::move_to(&path, &head)?;
        }
        drop(writing);
        let root = path.real_path().unwrap_or(path);
        // Where it is now: `head`, or where it stayed while the person talks to it.
        let at = janus_model::worktrees::head_of(&root).unwrap_or(head);
        let workdir = checkout.start_in(root.clone());
        Ok(LoopPlace { workdir, copy: Some((root, top.clone(), at, checkout.branch)) })
    }

    /// Remove a Loop's worktree and its entry in the repository (its project's, or the one the
    /// worktree still names), keeping what it left there as a patch like a deleted run's.
    async fn drop_loop_worktree(&self, def: &LoopDef) -> Result<()> {
        let path = RecordKind::Solo(SoloKind::Loop).dirs(&self.k.cfg.layout, &def.solo).work;
        let project_dir = self.library.find_project(&def.project)?.map(|project| PathBuf::from(project.path));
        let top = match &project_dir {
            Some(dir) => janus_base::git::query(dir, &["rev-parse", "--show-toplevel"])
                .await
                .ok()
                .map(|t| PathBuf::from(t.trim())),
            None => None,
        };
        let Some(repo) = janus_model::worktrees::repo_of(&path).or(top) else {
            // Neither names a repository: nothing of git to clean, the directory goes with the run.
            return Ok(());
        };
        let _writing = self.worktree_writes.take();
        janus_model::worktrees::remove(&repo, &path, &self.k.cfg.layout.deleted_runs(), &def.solo, "HEAD")?;
        Ok(())
    }

    /// Finish a Loop's open session (a turn in it is stopped) and wait for it to go; whether it went.
    async fn finish_loop_session(&self, def: &LoopDef) -> bool {
        let Some(solo) = self.solo(&def.solo) else { return true };
        let _ = self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Finish);
        for _ in 0..100 {
            if self.solo(&def.solo).is_none() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    }

    /// A Loop's project moved to another directory: its session follows it there, so it looks
    /// where its runs work. The open session is finished (a turn in it is stopped) and the next
    /// one opens in the new directory.
    async fn follow_project(&self, def: &LoopDef, workdir: &Path) -> Result<()> {
        let Some(row) = self.k.db.record(&def.solo)? else { bail!("值班的会话不存在") };
        let was = PathBuf::from(row.workdir.as_str());
        if was == workdir {
            return Ok(());
        }
        if !self.finish_loop_session(def).await {
            bail!("值班的会话没有结束，没法移到项目的新目录");
        }
        self.k.db.set_solo_workdir(&def.solo, &workdir.written())?;
        self.sessions.record(
            &def.solo,
            ev(EventKind::LoopMoved, Actor::Janus, format!("项目目录改为 {}，值班的会话随之移过去", workdir.display()))
                .data(json!({ "from": was, "to": workdir })),
        )?;
        Ok(())
    }

    /// Report a stall of the wake's turn the way the lead's is reported, for as long as it lasts. One
    /// that stands still, waiting on the person or stalled, gives its place among what Janus does on
    /// its own to the next.
    fn watch_wake(&self, run: &Arc<Solo>, id: &str) {
        let Some(solos) = self.me.upgrade() else { return };
        let (run, id) = (run.clone(), id.to_string());
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !solos.loops.timers.lock().unwrap().get(&id).is_some_and(|t| t.wake.is_some()) {
                    return;
                }
                solos.sessions.watchdog(&run);
                let still = run
                    .hub
                    .watch
                    .lock()
                    .unwrap()
                    .get(&SessionKey::Lead)
                    .is_some_and(janus_session::Watch::stands_still);
                if still {
                    let place = solos.loops.timers.lock().unwrap().get_mut(&id).and_then(|t| t.place.take());
                    drop(place);
                }
            }
        });
    }

    /// What a wake of Loop `def` tells it: where what it dispatched stands, oldest first, and what
    /// came in between `after` and `until` on its record (sequence numbers).
    fn wake_news(&self, def: &LoopDef, after: i64, until: i64, lang: Lang) -> Result<WakeNews> {
        let mut dispatched = self.k.db.dispatched_by(&def.id, 0, 50)?;
        dispatched.reverse();
        let ends = self.k.db.events_of(&def.solo, EventKind::LoopDispatchEnded, 0)?;
        let new: Vec<_> = ends.iter().filter(|e| e.seq > after && e.seq < until).cloned().collect();
        Ok(WakeNews {
            runs_at_work: self.runs_at_work(&dispatched),
            runs_ended: self.ended_runs(&new),
            chats_at_work: self.chats_at_work(&dispatched, &ends, lang)?,
            chats_ended: chats::ended_chats(&new),
            answers: self.loop_answers(&def.solo, after, until)?,
        })
    }

    /// The person's answers to the Loop's questions between two of its wakes (sequence numbers),
    /// with the questions.
    fn loop_answers(&self, run_id: &str, after: i64, until: i64) -> Result<Vec<(String, String, String)>> {
        let mut answered = self.k.db.events_of(run_id, EventKind::QuestionAnswered, after)?;
        answered.retain(|e| e.seq < until);
        if answered.is_empty() {
            return Ok(vec![]);
        }
        let asked = self.k.db.events_of(run_id, EventKind::QuestionEscalated, 0)?;
        Ok(answered
            .iter()
            .filter_map(|a| {
                let d = a.data.as_ref()?;
                let q = asked.iter().rev().find(|q| q.data.as_ref().is_some_and(|x| x["key"] == d["key"]))?;
                Some((
                    q.data.as_ref()?["question"].as_str().unwrap_or("").to_string(),
                    d["answer"].as_str().unwrap_or("").to_string(),
                    d["note"].as_str().unwrap_or("").to_string(),
                ))
            })
            .collect())
    }

    /// The `loop.woke` of the last wake of Loop session `solo` that went through to its end
    /// (`loop.slept`), 0 before any did: the wakes after it failed or were cut off.
    fn last_finished_wake(&self, solo: &str) -> Result<i64> {
        let Some(slept) = self.k.db.latest_event(solo, EventKind::LoopSlept)? else { return Ok(0) };
        if let Some(woke) = slept.data.as_ref().and_then(|d| d["woke"].as_i64()) {
            return Ok(woke);
        }
        // Slept before it said which wake it ended.
        let wakes = self.k.db.events_of(solo, EventKind::LoopWoke, 0)?;
        Ok(wakes.iter().rfind(|e| e.seq < slept.seq).map_or(0, |e| e.seq))
    }

    /// A wake that could not start or whose session broke off: on record, the clock goes on from
    /// now, and a wake that waited behind it comes next.
    fn wake_failed(&self, def: &LoopDef, error: &str) {
        if let Some(solo) = self.solo(&def.solo) {
            solo.hub.watch.lock().unwrap().remove(&SessionKey::Lead);
        }
        let wake = self.loops.timers.lock().unwrap().get(&def.id).and_then(|t| t.wake.clone()).unwrap_or_default();
        let mut data = json!({ "error": error, "reason": wake.reason });
        note_try(&mut data, wake.tried);
        let failed = ev(EventKind::LoopFailed, Actor::Janus, format!("值班没能开工：{error}")).data(data);
        let zone = self.k.time_zone();
        match self.end_wake(def, |kept| next_wake(def, now_ms(), kept, &zone), failed) {
            Some(reason) => self.wake_loop_later(&def.id, reason),
            // Janus may have been opened while it was failing.
            None => {
                janus_base::config::logged(self.make_up_wake(def), "making up for a Loop's wake");
            }
        }
    }

    /// Wake Loop `def` once for the last wake Janus began on its own that came to nothing (it failed,
    /// or Janus stopped in the middle), when Janus was opened since and that one made up for nothing
    /// itself (`janus_kernel::when`). Not when it wakes anyway: it is awake or in line, or a time of
    /// its own went by. Nor when it was paused since.
    fn make_up_wake(&self, def: &LoopDef) -> Result<()> {
        if def.state == LoopState::Paused {
            return Ok(());
        }
        let seq = |kind| Ok::<_, anyhow::Error>(self.k.db.latest_event(&def.solo, kind)?.map_or(0, |e| e.seq));
        let since = seq(EventKind::LoopSlept)?.max(seq(EventKind::LoopPaused)?);
        let mut tries = self.k.db.events_of(&def.solo, EventKind::LoopWoke, since)?;
        tries.extend(self.k.db.events_of(&def.solo, EventKind::LoopFailed, since)?);
        let last = tries.iter().filter_map(|e| Some((e.seq, try_of(e)?))).max_by_key(|(seq, _)| *seq);
        let Some((_, (t, reason))) = last.filter(|(_, (t, _))| self.k.opening.makes_up(t)) else { return Ok(()) };
        {
            let mut timers = self.loops.timers.lock().unwrap();
            let timer = timers.entry(def.id.clone()).or_default();
            let wakes_anyway = timer.next.is_some_and(|(at, _)| at <= now_ms());
            if wakes_anyway || timer.wake.is_some() || timer.waiting.is_some() || timer.due.is_some() {
                return Ok(());
            }
            timer.due = Some(Try { made_up: true, ..t });
        }
        // The person's wake may have taken in what was due: made up for, it is Janus's own again.
        let reason = if reason.by_person() { WakeReason::Timer } else { reason };
        self.wake_loop_later(&def.id, reason);
        Ok(())
    }

    /// Janus was opened: every Loop whose last wake came to nothing makes up for it.
    fn make_up_wakes(&self) {
        self.loops.bell.notify_one();
        for def in janus_base::config::logged(self.k.db.list::<LoopDef>(), "reading the Loops").unwrap_or_default() {
            janus_base::config::logged(self.make_up_wake(&def), "making up for a Loop's wake");
        }
    }

    /// A Loop's session ended on an error (it could not open, its agent exited): a wake in
    /// progress fails with it.
    pub fn loop_session_ended(&self, run: &Solo, error: &str) {
        let Some(def) = self.loop_of(&run.hub.id) else { return };
        if self.loops.timers.lock().unwrap().get(&def.id).is_some_and(|t| t.wake.is_some()) {
            self.wake_failed(&def, error);
        }
    }

    /// A turn of a Loop's session ended (before any message queued meanwhile goes in). If it was
    /// the wake's (the wake's message reached the agent by now): note what the project now has that
    /// the Loop changed, record when it wakes next and wake again if another wake came meanwhile.
    /// A turn the person started by talking to it changes nothing about its clock.
    pub fn loop_turn_ended(&self, run: &Solo) {
        let Some(def) = self.loop_of(&run.hub.id) else { return };
        // The wake stays taken while it settles, so a wake that comes now waits behind it.
        let Some((wake, kept)) =
            self.loops.timers.lock().unwrap().get(&def.id).and_then(|t| Some((t.wake.clone()?, asked(t))))
        else {
            return;
        };
        let reached = wake.msg.as_deref().is_some_and(|msg| {
            janus_base::config::logged(
                self.k.db.events(&run.hub.id, wake.woke),
                "reading whether a wake reached the agent",
            )
            .is_some_and(|later| janus_session::history::reached_agent(msg, &later))
        });
        if !reached {
            return;
        }
        run.hub.watch.lock().unwrap().remove(&SessionKey::Lead);
        // In its own worktree every change is the Loop's: nobody else works there.
        if let (Some(before), Some(base)) = (&wake.dirty_before, &wake.base) {
            let touched: Vec<String> = janus_model::worktrees::changed_since(&wake.workdir, base)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| !before.contains(f))
                .collect();
            if !touched.is_empty() {
                self.sessions.emit(
                    run,
                    ev(
                        EventKind::LoopTouched,
                        Actor::Janus,
                        format!("值班在自己的副本里改了 {} 个文件，下次开工前清掉", touched.len()),
                    )
                    .to(Actor::User)
                    .data(json!({ "files": touched })),
                );
            }
        }
        let now = now_ms();
        // The time it asked for in this turn, or one it asked for before that has not come yet.
        let chosen = wake.chosen_secs.map(|s| now + s * 1000).into_iter().chain(kept).min();
        let next = next_wake(&def, now, chosen, &self.k.time_zone());
        // What the wake did: the first line of its last message (the ones before it are progress).
        let woke = janus_base::config::logged(
            self.k.db.latest_event(&run.hub.id, EventKind::LoopWoke),
            "reading the last wake",
        )
        .flatten()
        .map_or(0, |e| e.seq);
        let summary = janus_base::config::logged(
            self.k.db.events_of(&run.hub.id, EventKind::MemberMessage, woke),
            "reading what a wake said",
        )
        .unwrap_or_default()
        .last()
        .and_then(|e| {
            let text = e.data.as_ref().and_then(|d| d["text"].as_str().map(str::to_owned)).unwrap_or(e.text.clone());
            text.lines().map(str::trim).find(|l| !l.is_empty()).map(|l| clip(l, 120))
        })
        .unwrap_or_default();
        let slept = ev(EventKind::LoopSlept, Actor::Janus, "这次干完了，摸会儿鱼").data(json!({
            "until": next.map(|n| n.0), "reason": next.map(|n| n.1), "summary": summary, "woke": wake.woke,
        }));
        if let Some(reason) = self.end_wake(&def, |_| next, slept) {
            self.wake_loop_later(&def.id, reason);
        }
    }

    /// The Loops whose time came by `now`, with why each wakes, to wake now; and how long until the
    /// clock looks again (none: until a timer changes).
    pub(crate) fn take_due(&self, now: i64) -> (Vec<(String, WakeReason)>, Option<Duration>) {
        let mut timers = self.loops.timers.lock().unwrap();
        let mut due = vec![];
        for (id, t) in timers.iter_mut() {
            let Some((at, reason)) = t.next.filter(|(at, _)| *at <= now) else { continue };
            // Its time came: used up either way, a Loop that is awake wakes again after.
            t.next = None;
            t.due = Some(Try { slot: at, at: now, made_up: false });
            if t.wake.is_some() {
                t.pending = Some(WakeReason::merge(t.pending, reason));
            } else {
                due.push((id.clone(), reason));
            }
        }
        let next = timers.values().filter_map(|t| t.next.map(|n| n.0)).min();
        (due, next.map(|at| Duration::from_millis((at - now).clamp(0, LOOK_EVERY_MS) as u64)))
    }

    /// Start the clock of every Loop: each wakes when its last `loop.scheduled` said. One that
    /// should have woken while the service was down wakes once now, however many times it missed,
    /// and so does one that something it dispatched came back to and that never woke for it, or
    /// whose last wake came to nothing (`make_up_wake`).
    /// A Loop whose project is gone (its deletion stopped halfway) is deleted now, in the background.
    pub fn start_loops(self: &Arc<Self>) -> Result<()> {
        for def in self.k.db.list::<LoopDef>()? {
            if self.library.project(&def.project).is_err() {
                let solos = self.clone();
                tokio::spawn(async move {
                    janus_base::config::logged(
                        solos.delete_loop(&def.id).await,
                        "deleting a Loop whose project is gone",
                    );
                });
                continue;
            }
            if def.state == LoopState::Paused {
                continue;
            }
            let last = |kind| self.k.db.latest_event(&def.solo, kind);
            let began =
                last(EventKind::LoopWoke)?.into_iter().chain(last(EventKind::LoopFailed)?).max_by_key(|e| e.seq);
            // Janus may have stopped after a wake began and before its next time was on record: the
            // time on record is the one that wake was for, and is not woken for again.
            let used = |scheduled: &Event| {
                let until = scheduled.data.as_ref().and_then(|d| d["until"].as_i64());
                began.as_ref().is_some_and(|b| {
                    b.seq > scheduled.seq && try_of(b).is_some() && until.is_some_and(|until| until <= b.ts)
                })
            };
            let next = match last(EventKind::LoopScheduled)?.filter(|e| !used(e)).and_then(|e| e.data) {
                Some(d) => d["until"]
                    .as_i64()
                    .map(|t| (t, WakeReason::parse(d["reason"].as_str().unwrap_or("")).unwrap_or(WakeReason::Timer))),
                None => next_wake(&def, now_ms(), None, &self.k.time_zone()),
            };
            self.loops.timers.lock().unwrap().entry(def.id.clone()).or_default().next = next;
            // What came back while it was paused did not wake it, and does not once it goes on.
            let told = began.as_ref().map_or(0, |e| e.seq).max(last(EventKind::LoopResumed)?.map_or(0, |e| e.seq));
            match last(EventKind::LoopDispatchEnded)?.filter(|e| e.seq > told) {
                Some(ended) => {
                    let missed = Try { slot: ended.ts, at: ended.ts, made_up: false };
                    self.loops.timers.lock().unwrap().entry(def.id.clone()).or_default().due = Some(missed);
                    self.wake_loop_later(&def.id, WakeReason::Dispatch);
                }
                None => self.make_up_wake(&def)?,
            }
        }
        let solos = self.clone();
        tokio::spawn(async move {
            loop {
                let (due, wait) = solos.take_due(now_ms());
                for (id, reason) in due {
                    solos.wake_loop_later(&id, reason);
                }
                let bell = solos.loops.bell.notified();
                match wait {
                    Some(w) => {
                        let _ = tokio::time::timeout(w, bell).await;
                    }
                    None => bell.await,
                }
            }
        });
        Ok(())
    }
}

/// Say in `data` what Janus began a wake for on its own.
fn note_try(data: &mut Value, tried: Option<Try>) {
    if let Some(t) = tried {
        (data["due"], data["began"], data["madeUp"]) = (json!(t.slot), json!(t.at), json!(t.made_up));
    }
}

/// The wake Janus began on its own that `e` (`loop.woke`, or the `loop.failed` of one that did not
/// come to that) records, and why it woke; none for the person's, or from before that was recorded.
fn try_of(e: &Event) -> Option<(Try, WakeReason)> {
    let d = e.data.as_ref()?;
    let (slot, at, made_up) = (d["due"].as_i64()?, d["began"].as_i64()?, d["madeUp"].as_bool()?);
    Some((Try { slot, at, made_up }, WakeReason::parse(d["reason"].as_str()?)?))
}

/// Whether two paths name the same directory (`/var` and `/private/var` on macOS).
fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || a.real_path().ok().is_some_and(|x| b.real_path().ok().is_some_and(|y| x == y))
}

/// Loops by what needs the person first: one that failed, then those at work, then the sleeping
/// ones by when they wake next (those without a time after them), the paused last; otherwise in
/// the order they were made.
fn by_attention(loops: &mut [Value]) {
    loops.sort_by_key(|l| {
        let rank = match l["status"]["phase"].as_str() {
            Some("failed") => 0,
            Some("awake") => 1,
            Some("paused") => 3,
            _ => 2,
        };
        (rank, l["status"]["nextWakeAt"].as_i64().unwrap_or(i64::MAX))
    });
}

impl Solos {
    /// What the Loops do on what happened (`Happened`, heard by `Solos`): a goal run a Loop
    /// dispatched that ended wakes it, and so does a chat it opened that answered it, broke off or was
    /// stopped by the person before it did; a deleted project's Loops go with it.
    pub(crate) fn loops_heard(self: &Arc<Self>, what: Happened<'_>) {
        let solos = self.clone();
        match what {
            Happened::Status { id, owner: LogOwner::Run, status } => solos.dispatch_ended(id, status),
            Happened::ChatStopped(id)
            | Happened::Status { id, owner: LogOwner::Solo, status: RecordStatus::Cancelled } => {
                let id = id.to_string();
                tokio::spawn(async move {
                    janus_base::config::logged(
                        solos.chat_cut_off(&id, ChatEnd::Stopped, ""),
                        "telling a Loop that a chat it opened was stopped",
                    );
                });
            }
            Happened::ChatReplied { id, text } => {
                janus_base::config::logged(
                    solos.chat_answered(id, text),
                    "telling a Loop what a chat it opened replied",
                );
            }
            Happened::ChatBrokeOff { id, error } => {
                janus_base::config::logged(
                    solos.chat_broke_off(id, error),
                    "telling a Loop that a chat it opened broke off",
                );
            }
            Happened::TimeZoneChanged => solos.reschedule_loops(),
            Happened::Opened => solos.make_up_wakes(),
            _ => {}
        }
    }
}

/// A Loop's session as a kind of Solo (`Solos::kinds`): it is told how the Loop works and
/// what the project remembers, its turns settle its wakes, and an answer to its question wakes it.
pub struct LoopHooks;

impl KindHooks for LoopHooks {
    fn collaboration(&self, solos: &Solos, solo: &Solo) -> String {
        format!("{}{}", solos.loop_collaboration(solo), solos.memories.memory_section(solo, MemoryAccess::Write))
    }

    fn turn_ended(&self, solos: &Solos, solo: &Solo, _text: &str) -> Result<Next> {
        solos.loop_turn_ended(solo);
        solos.unanswered_turn(&solo.hub.id);
        Ok(Next::GoOn)
    }

    fn broke_off(&self, solos: &Solos, solo: &Solo, error: &str) {
        solos.loop_session_ended(solo, error);
        solos.answerer_broke_off(&solo.hub.id, error);
    }

    /// The wake that broke off goes on: its turn in the new session is watched as the first was.
    fn went_on(&self, solos: &Solos, solo: &Arc<Solo>) {
        let Some(def) = solos.loop_of(&solo.hub.id) else { return };
        if solos.loops.timers.lock().unwrap().get(&def.id).is_some_and(|t| t.wake.is_some()) {
            solos.sessions.watch_session(solo, &SessionKey::Lead, 0);
            solos.watch_wake(solo, &def.id);
        }
    }

    fn outdated(&self, solos: &Solos, id: &str) -> Result<bool> {
        solos.loop_of(id).map_or(Ok(false), |def| solos.watcher_outdated(&def))
    }

    fn reopening(&self, solos: &Solos, row: &mut RecordRow) -> Result<()> {
        solos.loop_of(&row.id).map_or(Ok(()), |def| solos.follow_watcher(&def, row))
    }

    /// A Loop does not wait for the answer to its question: the answer wakes it.
    fn answered(&self, solos: &Solos, solo: &Solo) {
        if let Some(def) = solos.loop_of(&solo.hub.id) {
            solos.wake_loop_later(&def.id, WakeReason::Answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::schedule::Schedule;

    #[test]
    fn a_time_it_asks_for_counts_only_before_its_schedule() {
        let mut def = LoopDef {
            id: "l".into(),
            project: "w".into(),
            name: String::new(),
            by: Default::default(),
            prompt: "p".into(),
            schedule: Some(Schedule::new("0 * * * *", &TimeZone::UTC).unwrap()),
            to: None,
            state: LoopState::Active,
            solo: "r".into(),
        };
        let now = 1_795_000_000_000 - 1_795_000_000_000 % 3_600_000 + 600_000; // ten past an hour
        let hour = now + 50 * 60_000;
        assert_eq!(next_wake(&def, now, None, &TimeZone::UTC), Some((hour, WakeReason::Timer)));
        assert_eq!(next_wake(&def, now, Some(now + 60_000), &TimeZone::UTC), Some((now + 60_000, WakeReason::Chosen)));
        assert_eq!(next_wake(&def, now, Some(hour + 1), &TimeZone::UTC), Some((hour, WakeReason::Timer)));
        def.schedule = None;
        assert_eq!(next_wake(&def, now, None, &TimeZone::UTC), None);
        assert_eq!(next_wake(&def, now, Some(hour + 1), &TimeZone::UTC), Some((hour + 1, WakeReason::Chosen)));
        def.state = LoopState::Paused;
        assert_eq!(next_wake(&def, now, Some(now + 60_000), &TimeZone::UTC), None);
    }

    #[test]
    fn loops_are_listed_by_what_needs_the_person_first() {
        let l = |id: &str, phase: &str, next: Option<i64>| json!({ "id": id, "status": { "phase": phase, "nextWakeAt": next } });
        let mut loops = vec![
            l("p", "paused", Some(1)),
            l("late", "sleeping", Some(30)),
            l("never", "sleeping", None),
            l("soon", "sleeping", Some(10)),
            l("awake", "awake", None),
            l("failed", "failed", None),
        ];
        by_attention(&mut loops);
        let ids: Vec<&str> = loops.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["failed", "awake", "soon", "late", "never", "p"]);
    }
}
