//! A Loop's `dispatch`: what it found to change, handed to a team as a goal run or to one person as a
//! chat (`super::chats`), once per key; and how a run it dispatched ends for it.

use super::WakeReason;
use crate::Solos;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_kernel::Change;
use janus_kernel::records::{DispatchedRecord, RecordRow, RecordsDb};
use janus_library::loops::LoopDef;
use janus_model::pending::{LoggedPause, PauseCause};
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, Event, ev};
use janus_model::record::status::{RecordStatus, RunOrigin};
use janus_model::record::{Actor, LogOwner, RecordKind};
use janus_model::run::origin::{NewGoal, Origin};
use janus_model::run::status::MergeState;
use janus_model::session::number;
use janus_model::who::{One, Who};
use serde_json::{Value, json};

/// One thing a Loop hands out: its key for it, what to do about it (or what is new), and where it
/// came from.
pub(super) struct Handed<'a> {
    pub(super) key: &'a str,
    pub(super) goal: &'a str,
    pub(super) source: Option<&'a str>,
}

impl Solos {
    /// `dispatch`: what the Loop found goes to whom it hands work to (`LoopDef.to`), a team's as a
    /// goal run in the Loop's project, through the dispatch queue, one person's as a chat there. The
    /// key is the Loop's word for what it is about; a key the project already has is not dispatched
    /// again, also when two dispatches of it come at once (the database keeps one). `goal` then goes
    /// to the run or chat this Loop dispatched for it as news instead, while it can take it. With
    /// `question`, `goal` answers what something it dispatched asked it.
    // @project-doc docs/domains/20261121-loops.md#dispatch
    pub(super) async fn loop_dispatch(&self, def: &LoopDef, args: &Value, lang: Lang) -> Result<String> {
        let goal = args["goal"].as_str().unwrap_or("").trim();
        let key = args["key"].as_str().unwrap_or("").trim();
        if let Some(asked) = args["question"].as_str().map(str::trim).filter(|q| !q.is_empty()) {
            let n = number::of(asked).with_context(|| {
                tr!(
                    lang,
                    "question 要照抄消息里给出的编号，例如 #4",
                    "question takes the number a message gave you, such as #4"
                )
            })?;
            return self.answer_numbered(&def.solo, n, goal, lang).await;
        }
        if goal.is_empty() || key.is_empty() {
            bail!(tr!(lang, "goal 和 key 都不能为空", "goal and key must both be given"));
        }
        let source = args["source_url"].as_str().map(str::trim).filter(|s| !s.is_empty());
        let handed = Handed { key, goal, source };
        if let Some(there) = self.k.db.dispatched(&def.project, RunOrigin::Loop, key)? {
            return self.handed_again(def, &there, &handed, lang).await;
        }
        let made = match &def.to {
            Some(Who::Employee(id)) => self.open_dispatched_chat(def, &One::Employee(id.clone()), &handed, lang).await,
            Some(Who::Agent(id)) => self.open_dispatched_chat(def, &One::Agent(id.clone()), &handed, lang).await,
            Some(team @ (Who::Preset(_) | Who::Team(_))) => self.queue_dispatched_run(def, team, &handed, lang).await,
            None => bail!(tr!(
                lang,
                "这个值班只告诉用户，不派活：把发现写在回复里",
                "This Loop only tells the person and hands work to nobody: say what you found in your reply"
            )),
        };
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        match made {
            Ok(said) => Ok(said),
            // Another dispatch of the key came first.
            Err(err) => match self.k.db.dispatched(&def.project, RunOrigin::Loop, key)? {
                Some(there) => self.handed_again(def, &there, &handed, lang).await,
                None => Err(err),
            },
        }
    }

    /// The key is dispatched already, as `there`.
    async fn handed_again(
        &self,
        def: &LoopDef,
        there: &DispatchedRecord,
        handed: &Handed<'_>,
        lang: Lang,
    ) -> Result<String> {
        match there.owner {
            LogOwner::Run => self.dispatched_again(def, &there.id, handed.key, handed.goal, lang),
            LogOwner::Solo => self.chat_dispatched_again(def, &there.id, handed, lang).await,
        }
    }

    /// `handed` as a goal run of `team`, on the queue of the Loop's project.
    async fn queue_dispatched_run(&self, def: &LoopDef, team: &Who, handed: &Handed<'_>, lang: Lang) -> Result<String> {
        let Handed { key, goal, source } = *handed;
        let origin = Origin::Loop { id: def.id.clone(), key: key.to_string(), source: source.map(str::to_owned) };
        let who = team.clone();
        let order = NewGoal { project: def.project.clone(), who, goal: goal.into(), origin, ..Default::default() };
        let id = self.runs.enqueue(order).await?;
        let status = self.k.db.record(&id)?.map(|r| r.status.as_str()).unwrap_or_default();
        Ok(tr!(lang, "已派出任务 {id}（{status}）。", "Dispatched run {id} ({status})."))
    }

    /// A key the project already dispatched, as run `id`. While that run works and this Loop
    /// dispatched it, `news` goes to its lead, as a message from Janus that says it comes from the
    /// Loop, in that run's language; otherwise the Loop hears what became of the run.
    fn dispatched_again(&self, def: &LoopDef, id: &str, key: &str, news: &str, lang: Lang) -> Result<String> {
        let row = self.k.db.record(id)?.with_context(|| tr!(lang, "没有任务 {id}", "No run {id}"))?;
        let status = row.status;
        let mine = row.origin.loop_id() == Some(def.id.as_str());
        let title = def.title();
        let told = match status {
            RecordStatus::Starting | RecordStatus::Running if mine => self.runs.tell_from_loop(id, &title, news)?,
            _ => false,
        };
        if told {
            if let Some(p) = self.dispatch_pause(id) {
                let paused = p.words(lang);
                return Ok(tr!(
                    lang,
                    "key {key} 的任务 {id} 没有结束，没有再派：{paused}。goal 已留给它的负责人，继续后它会读到。",
                    "The run for key {key}, {id}, has not ended, so nothing was dispatched: {paused}. goal was left for its lead, who reads it once the run goes on."
                ));
            }
            return Ok(tr!(
                lang,
                "key {key} 的任务 {id} 还在进行，没有再派：goal 已转告给它的负责人。",
                "The run for key {key}, {id}, is still at work, so nothing was dispatched: goal went to its lead as news."
            ));
        }
        let mut out = tr!(
            lang,
            "key {key} 已经派出过：任务 {id}，状态 {status}。没有再派。",
            "Key {key} was already dispatched: run {id}, status {status}. Not dispatched again."
        );
        if !mine {
            out.push_str(
                lang.pick(" 它不是你派出的，转告不了。", " You did not dispatch it, so nothing was passed on."),
            );
        } else if matches!(status, RecordStatus::Queued | RecordStatus::Starting | RecordStatus::Interrupted) {
            out.push_str(lang.pick(
                " 它现在没有在工作，转告不了；等它开始工作后再转告。",
                " It is not at work now, so nothing was passed on; pass it on once it is.",
            ));
        }
        if let Some(why) = self.delivered_merge(id, status).and_then(|m| not_on_branch(m, lang)) {
            out.push_str(&tr!(lang, " 它{why}。", " Its result: {why}."));
        }
        if let Some(outcome) = self.dispatch_outcome(id, status) {
            let outcome = clip(&outcome, 600);
            out.push_str(&format!("\n{outcome}"));
        }
        Ok(out)
    }

    /// What a dispatched run that ended came to: its delivery's summary, or why it failed.
    fn dispatch_outcome(&self, run: &str, status: RecordStatus) -> Option<String> {
        match status {
            RecordStatus::Delivered => self.runs.last_delivery_text(run),
            RecordStatus::Failed => janus_base::config::logged(
                self.k.db.latest_event(run, EventKind::RunFailed),
                "reading why a run failed",
            )
            .flatten()
            .map(|e| e.text),
            _ => None,
        }
    }

    /// The runs among `dispatched` that have not ended, as a wake lists them.
    pub(super) fn runs_at_work(&self, dispatched: &[RecordRow]) -> Vec<Dispatched> {
        dispatched
            .iter()
            .filter(|r| r.kind == RecordKind::Goal)
            .filter(|r| {
                matches!(
                    r.status,
                    RecordStatus::Queued | RecordStatus::Starting | RecordStatus::Running | RecordStatus::Interrupted
                )
            })
            .map(|r| Dispatched {
                key: r.origin.dispatch_key().unwrap_or_default().to_string(),
                paused: self.dispatch_pause(&r.id),
                run: r.id.clone(),
                status: r.status,
                ..Default::default()
            })
            .collect()
    }

    /// Whether dispatched run `id` is paused, and by whom: Janus's pause is the run's view's (it
    /// outlives a restart), the person's the service's memory.
    fn dispatch_pause(&self, id: &str) -> Option<DispatchPause> {
        match janus_base::config::logged(self.views.pause(id), "reading why a dispatched run is paused").flatten() {
            Some(LoggedPause::Janus(causes)) => Some(DispatchPause::Janus(causes)),
            _ => self.runs.paused(id).then_some(DispatchPause::Person),
        }
    }

    /// Where delivered run `run`'s last delivery left its result (`merge.state`); none for a run
    /// that is not delivered. `status` is what the caller saw; the record says whether it is still so
    /// (its lead may have gone on since the end was noted), and what was merged since counts.
    fn delivered_merge(&self, run: &str, status: RecordStatus) -> Option<MergeState> {
        let now = janus_base::config::logged(self.k.db.record(run), "reading a dispatched run").flatten();
        if status != RecordStatus::Delivered || now.is_none_or(|r| r.status != RecordStatus::Delivered) {
            return None;
        }
        janus_base::config::logged(self.k.db.last_delivery(run), "reading a delivery")
            .flatten()
            .and_then(|e| MergeState::of_delivery(e.data.as_ref()?))
    }

    /// The runs whose end `ended` (`loop.dispatch_ended`) records, each with what it came to: the delivery's summary, why it failed, or that it was cancelled.
    pub(super) fn ended_runs(&self, ended: &[Event]) -> Vec<Dispatched> {
        ended
            .iter()
            .filter_map(|e| {
                let d = e.data.as_ref()?;
                let run = d["run"].as_str()?.to_string();
                let status = RecordStatus::parse(d["status"].as_str()?)?;
                let outcome = self.dispatch_outcome(&run, status);
                let merge = self.delivered_merge(&run, status);
                let key = d["key"].as_str().unwrap_or("").to_string();
                Some(Dispatched { run, key, status, outcome, merge, ..Default::default() })
            })
            .collect()
    }

    /// A run status changed: when it is the end (delivered, failed, cancelled) of a goal run a Loop
    /// dispatched, the Loop's session notes it (`loop.dispatch_ended`) and the Loop wakes to judge
    /// it. A run owns its goal until it ends, so this is when the Loop looks at its work.
    pub fn dispatch_ended(&self, run_id: &str, status: RecordStatus) {
        if !matches!(status, RecordStatus::Delivered | RecordStatus::Failed | RecordStatus::Cancelled) {
            return;
        }
        // Out of the caller's way: it may hold the locks noting needs.
        let Some(solos) = self.me.upgrade() else { return };
        let run_id = run_id.to_string();
        tokio::spawn(async move {
            let Ok(Some(row)) = solos.k.db.record(&run_id) else { return };
            let Some(loop_id) = row.origin.loop_id() else { return };
            let Ok(def) = solos.loop_def(loop_id) else { return };
            let key = row.origin.dispatch_key().unwrap_or_default();
            solos.note_dispatch_ended(
                &def,
                ev(EventKind::LoopDispatchEnded, Actor::Janus, format!("派出的任务 {run_id}（{key}）{status}"))
                    .data(json!({ "run": run_id, "key": key, "status": status })),
            );
        });
    }

    /// Something Loop `def` dispatched came to an end: `ended` goes on its session's record, and it
    /// wakes to judge it.
    pub(super) fn note_dispatch_ended(&self, def: &LoopDef, ended: Ev) {
        janus_base::config::logged(
            self.sessions.note(&self.registry, &def.solo, ended),
            "recording that something a Loop dispatched ended",
        );
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        self.wake_loop_later(&def.id, WakeReason::Dispatch);
    }
}

/// A run the Loop dispatched, as a wake lists it: one at work, or one that ended since the last.
#[derive(Default)]
pub(super) struct Dispatched {
    pub(super) run: String,
    pub(super) key: String,
    pub(super) status: RecordStatus,
    /// For one that ended: the delivery's summary, or why it failed.
    pub(super) outcome: Option<String>,
    /// For one at work: it is paused, and nothing starts in it until the person continues it (D2).
    pub(super) paused: Option<DispatchPause>,
    /// For a delivered one: where its result is, when it is not on the project's branch (D3).
    pub(super) merge: Option<MergeState>,
}

/// Who paused a run the Loop dispatched.
pub(super) enum DispatchPause {
    Person,
    /// Janus, because these sessions broke off again after they were reopened.
    Janus(Vec<PauseCause>),
}

impl DispatchPause {
    /// What the Loop is told about it, after the run's state.
    pub(super) fn words(&self, lang: Lang) -> String {
        match self {
            DispatchPause::Person => {
                lang.pick("用户暂停了它，等用户继续", "the person paused it; it waits for them").into()
            }
            DispatchPause::Janus(causes) => {
                let why: Vec<String> = causes
                    .iter()
                    .map(|c| {
                        let who = if c.subtask.is_empty() {
                            lang.pick("负责人", "the lead").to_string()
                        } else {
                            c.subtask.clone()
                        };
                        format!("{who}{}{}", lang.pick("：", ": "), clip(&c.error, 120))
                    })
                    .collect();
                let why = why.join(lang.pick("；", "; "));
                tr!(
                    lang,
                    "Janus 暂停了它，等用户处理（会话重新打开后还是断了：{why}）；用户处理好继续之前它不会再动，不要因此再派",
                    "Janus paused it for the person to deal with (sessions broke off again after they were reopened: {why}); it does not move until the person continues it, so do not dispatch it again"
                )
            }
        }
    }
}

/// What the Loop is told about a delivered run whose result is not on the project's branch, when
/// `merge` says so: it does not see those changes in its copy, which is no reason to dispatch the
/// work again (D3).
pub(super) fn not_on_branch(merge: MergeState, lang: Lang) -> Option<&'static str> {
    match merge {
        MergeState::Held => Some(lang.pick(
            "它有没做完的部分，结果还留在任务自己的副本里，没有放进项目的分支，用户在那个任务的对话里要求了才合并；你的副本里看不到这些修改，不要因此再派",
            "it left work unfinished, so its result waits in the run's own copy, not on the project's branch, until the person asks for it in that run's conversation; you do not see those changes in your copy, which is no reason to dispatch it again",
        )),
        MergeState::Resolving | MergeState::Conflict | MergeState::Blocked => Some(lang.pick(
            "结果还没放进项目的分支（合并没有完成，等负责人或用户处理）；你的副本里看不到这些修改，不要因此再派",
            "its result is not on the project's branch yet (the merge is not done; the lead or the person deals with it); you do not see those changes in your copy, which is no reason to dispatch it again",
        )),
        MergeState::Waiting => Some(lang.pick(
            "另一个任务正在直接改用户的文件夹，它的结果等那个任务结束后自动合并；你的副本里现在还看不到这些修改，不要因此再派",
            "another run is changing the person's folder itself, and its result is merged by itself once that one is over; you do not see those changes in your copy yet, which is no reason to dispatch it again",
        )),
        MergeState::Merged | MergeState::Nothing | MergeState::InPlace => None,
    }
}
