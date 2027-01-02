//! What the steward's agent is at and what the person does with what it did. Two lanes run at
//! once: the conversation's agent, which stays and answers the person and the daily ask for a
//! brief (`conversation`), and the background, one short session of the agent at a time: a look
//! over what came in (with a folder due to be tidied), the nightly revisit of the wiki, a
//! collection from the connected accounts (`collect`), a routine of the person's (`routines`), or settling the wiki's conflicts. Neither
//! lane waits for the other.
//!
//! Notifications are collected every minute (macOS keeps them only a while), the other local
//! sources at their own pace, the connected accounts as each is due, and all of them before a
//! look.
//!

use crate::Steward;
use crate::agent::conversation::{Answer, Waits};
use crate::agent::model_error::ModelFailure;
use crate::agent::{prompts, tools};
use crate::sidecar::{NeededBy, PATIENCE};
use crate::sources::Pace;
use crate::store::StewardDb;
use crate::store::activity::{Activity, ActivityData, ActivityKind, OrganizedLog, RevisitedLog, Timed};
use crate::store::channels::{ChannelsDb, Delivery};
use crate::store::{Message, MessageKind, Picture, Via};
use crate::{Source, SourceKind};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::when::Try;
use janus_model::attachments::Checked;
use serde_json::{Value, json};
use std::sync::Arc;

/// How often folders, session records and notes are collected while the steward is set up.
pub const COLLECT_EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// The steward's minute: how often it looks whether its brief, a look or the nightly revisit is
/// due, reads the notifications (macOS drops them soon) and the calendar and reminders when due,
/// and collects the connected accounts that are due.
pub const TICK: std::time::Duration = std::time::Duration::from_secs(60);

/// How long after an answer, with nothing more asked, the conversation's agent folds a long
/// context ahead of need (`compaction.idleMs`): so late that a person who goes on writing seldom
/// has it given up under way.
pub const FOLD_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// The sources each timer collects.
pub const NOTIFICATION_SOURCES: &[SourceKind] = &[SourceKind::Notifications];
pub const OTHER_SOURCES: &[SourceKind] = &[SourceKind::Folder, SourceKind::Sessions];
/// Connected accounts and this Mac's apps are looked at every minute, and each collected once it
/// is due (`every`).
pub const CONNECTOR_SOURCES: &[SourceKind] = &[SourceKind::Connector];
/// How far back the first look over what came in goes, before the wiki has been made.
const FIRST_LOOK_MS: i64 = 30 * DAY_MS;
const DAY_MS: i64 = 24 * 3600 * 1000;
/// How many new items one look reads; the rest wait for the next.
pub(crate) const LOOK_MAX: usize = 60;

/// What the agent is at.
// @project-doc docs/domains/20261202-steward.md#wakes
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// The conversation's agent answering the person.
    Reply,
    /// The conversation's agent answering Janus's daily ask for the brief: the same agent and
    /// tools as `Reply`; its answer is kept as the brief.
    Brief,
    /// Looking over what came in, and a folder due to be tidied: follow-ups, the wiki, a plan.
    Organize,
    /// The nightly revisit of the wiki as it is: duplicates, stale items, missing links, the open
    /// follow-ups; no new pages or follow-ups.
    Revisit,
    /// Reading the connected accounts that are due and keeping what is worth it as items
    /// (`collect`): their read-only tools and its own, nothing else.
    Collect,
    /// Settling where the wiki and the person's Git repository changed the same lines
    /// (`wiki::merge`): reading the wiki and picking a side, nothing else.
    Merge,
    /// Doing a routine the person agreed to (`routines`), when it is due or they ask: reading, and a
    /// draft. They are mostly not there and what it reads is others' words, so it has no tool that
    /// acts.
    Routine,
}

impl Job {
    /// Whether this wake may use a tool for `p`. The conversation's agent has one set of tools
    /// whatever it answers, changing only with what the person allows (`tools::definitions`);
    /// each background wake has what its end needs.
    pub fn may_use(self, p: tools::Purpose) -> bool {
        use tools::Purpose::*;
        match self {
            Job::Reply | Job::Brief => !matches!(p, Skip | Merge | Draft),
            Job::Organize => matches!(p, Read | Wiki | Skip | FollowUp | Keep | Look | Folder),
            Job::Revisit => matches!(p, Read | Wiki | Keep),
            // Only its own tools (`connectors::collect::CollectTool`): its accounts' read-only
            // tools and keeping what they return.
            Job::Collect => false,
            Job::Merge => matches!(p, Read | Merge),
            Job::Routine => matches!(p, Read | Look | Standing | FollowUp | Draft),
        }
    }
}

impl Job {
    /// What it is of what the steward does when due; none for what waits for no time of its own.
    pub(crate) fn timed(self) -> Option<Timed> {
        match self {
            Job::Organize => Some(Timed::Organize),
            Job::Brief => Some(Timed::Brief),
            Job::Revisit => Some(Timed::Revisit),
            // A routine's times are on its own record (`steward_routine_runs`).
            Job::Reply | Job::Collect | Job::Merge | Job::Routine => None,
        }
    }
}

/// What each lane is at: the conversation's agent (and since when: the page counts how long the
/// person has waited), and the background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Doing {
    pub front: Option<Begun>,
    pub back: Option<Job>,
}

/// A run of the conversation's agent: what it is at, and when it began (ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Begun {
    pub job: Job,
    pub at: i64,
}

impl Doing {
    /// Whether either is at anything.
    pub(crate) fn any(&self) -> bool {
        self.front.is_some() || self.back.is_some()
    }

    /// Whether `job` is under way.
    pub fn at(&self, job: Job) -> bool {
        self.front_job() == Some(job) || self.back == Some(job)
    }

    /// What the conversation's agent is at.
    pub fn front_job(&self) -> Option<Job> {
        self.front.map(|b| b.job)
    }
}

/// The night whose revisit is due by now: today's revisit time (`revisit_at`, the minute of the
/// day in Janus's time) once it has come, else yesterday's (`midnight` and `minute` of today).
pub fn revisit_slot(midnight: i64, minute: i64, revisit_at: crate::DayMinute) -> i64 {
    let at = midnight + revisit_at.get() * 60 * 1000;
    if minute >= revisit_at.get() { at } else { at - DAY_MS }
}

/// What the person writes in the app (`POST /api/steward/messages`): words, pictures, or both.
#[derive(serde::Deserialize, Default)]
pub struct MessageAsk {
    #[serde(default)]
    pub text: String,
    /// Pictures as a run's message takes them (`attachments::decode` checks each).
    #[serde(default)]
    pub images: Vec<Value>,
}

/// What one wake keeps while it runs: made by whoever wakes the agent, handed to each of its
/// tools, and read back once it ends. Nothing of it is on `Steward`, so a wake that fails or is
/// stopped half way leaves nothing to the next.
pub(crate) struct Wake {
    /// What it is doing, with what that alone keeps.
    pub task: Task,
    /// The message it will write (its reply or brief): what it logs carries it as `by`, so the
    /// page can say what each brief and reply did.
    pub by: Option<String>,
    /// The person's newest message it answers: what it hands off carries their words
    /// (`projects`).
    pub said: Option<Message>,
    /// How often the conversation had been stopped when its run began (`Talking::stops`): its
    /// commands and calls end with the next. The conversation's alone.
    pub era: u64,
    /// The person's messages (ids) that still wait for an answer as it calls a tool, given to it or
    /// not yet: `search_conversation` leaves them out.
    pub unanswered: std::collections::HashSet<String>,
    /// Of the messages given to it that still wait for an answer, the newest from a chat app: where a file it
    /// sends goes (`Steward::gives_to`).
    pub in_chat: Option<Message>,
    /// The items it read: the only ones it may cite in the wiki. The conversation's agent keeps
    /// them from one run to the next, until the conversation is cleared.
    pub read: std::collections::HashSet<String>,
    /// The items of agent sessions it was shown: once one is gone, a background wake writes
    /// nothing more (`Wake::lost`).
    pub sessions: std::collections::HashSet<String>,
    /// Whether it was refused a write for that.
    pub cut_short: bool,
    /// The calls it made and what they answered: one that goes round in circles is refused.
    pub repeats: crate::agent::loops::Repeats,
    /// The connectors it looked into, and how many times each.
    pub looked: Vec<crate::store::Looked>,
    /// The collaboration tools it called, in order.
    pub calls: Vec<crate::store::Called>,
    /// The wiki pages (paths) given its run because the person's words name them
    /// (`Steward::named_pages`): the answer kept next lists them.
    pub pages: Vec<String>,
    /// What it did to the wiki, a line each page it changed: what a look appends to `log.md`,
    /// before the pages it let be.
    pub wiki_lines: Vec<String>,
    /// The pages it let be, by reason (`skip_page`).
    pub skipped: Vec<crate::wiki::Skipped>,
    /// The plan it proposed: one a wake.
    pub planned: Option<String>,
}

/// What a wake is doing (its `Job`), with what only that job keeps.
pub(crate) enum Task {
    Reply,
    Brief,
    /// Looking over what came in; `first_look`: the first, a month back, whose pages are not
    /// marked new to the person, or every page would be.
    Organize {
        first_look: bool,
    },
    Revisit,
    /// The connectors a collection reads, what their tools returned, and what it kept and left.
    Collect(crate::connectors::collect::Collecting),
    /// The conflicts a merge settles, and what it picked so far.
    Merge(crate::wiki::merge::Merging),
    /// What a routine's wake handed in so far.
    Routine(crate::routines::Drafting),
}

impl Task {
    /// The task of `job`, for a test: a collection and a merge carry what they read, so have
    /// none of their own.
    #[cfg(test)]
    pub(crate) fn of(job: Job) -> Task {
        match job {
            Job::Reply => Task::Reply,
            Job::Brief => Task::Brief,
            Job::Organize => Task::Organize { first_look: false },
            Job::Revisit => Task::Revisit,
            Job::Routine => Task::Routine(Default::default()),
            Job::Collect | Job::Merge => panic!("{job:?} carries what it reads"),
        }
    }

    pub(crate) fn job(&self) -> Job {
        match self {
            Task::Reply => Job::Reply,
            Task::Brief => Job::Brief,
            Task::Organize { .. } => Job::Organize,
            Task::Revisit => Job::Revisit,
            Task::Collect(_) => Job::Collect,
            Task::Merge(_) => Job::Merge,
            Task::Routine(_) => Job::Routine,
        }
    }
}

impl Wake {
    pub(crate) fn new(task: Task, by: Option<String>, said: Option<Message>) -> Wake {
        Wake {
            task,
            by,
            said,
            era: 0,
            unanswered: Default::default(),
            in_chat: None,
            read: Default::default(),
            sessions: Default::default(),
            cut_short: false,
            repeats: Default::default(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
            wiki_lines: vec![],
            skipped: vec![],
            planned: None,
        }
    }

    pub(crate) fn job(&self) -> Job {
        self.task.job()
    }

    /// Its lines of `log.md`: the pages it changed, then the pages it let be, a line a reason.
    pub(crate) fn wiki_log(&self, l: Lang) -> Vec<String> {
        self.wiki_lines.iter().cloned().chain(self.skipped.iter().map(|s| s.line(l))).collect()
    }

    /// Whether it is the first look over what came in.
    pub(crate) fn first_look(&self) -> bool {
        matches!(self.task, Task::Organize { first_look: true })
    }
}

/// A wake's tool calls, answered by the steward's tools.
struct WakeTalk<'a> {
    app: &'a Arc<Steward>,
    wake: &'a mut Wake,
    by: NeededBy,
    l: janus_base::lang::Lang,
}

impl crate::sidecar::Talk for WakeTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        self.app.steward_tool(self.wake, name, args, self.l).await
    }

    fn stuck(&self) -> bool {
        self.wake.repeats.stuck()
    }

    fn waits(&mut self, failure: Option<&ModelFailure>) {
        // A run for the person waits for nothing, so this is the background's.
        if self.by == NeededBy::Background {
            self.app.state.back.waits.send_replace(failure.cloned());
        }
    }
}

impl Steward {
    /// A wake began in the front lane (`front`) or the background, already noted in `doing`: the
    /// page hears of it now, and once it ends, however it ends, its lane is at nothing.
    pub(crate) fn awake(self: &Arc<Self>, front: bool) -> crate::held::Raised {
        self.steward_changed();
        let app = self.clone();
        crate::held::Raised::on_drop(move || {
            {
                let mut doing = app.state.doing.lock().unwrap();
                match front {
                    true => {
                        doing.front = None;
                        app.state.talking.waits.send_replace(Waits::default());
                    }
                    false => {
                        doing.back = None;
                        app.state.back.waits.send_replace(None);
                    }
                }
            }
            app.steward_changed();
        })
    }

    /// Run one background wake (`wake`: its job and what it keeps) with `prompt`, its lock
    /// (`busy`) already held: one at a time, beside the conversation's agent. Its last words
    /// come back. Stopping the background (`stop_back`) ends it, and it comes back an error even
    /// when it ended by itself just then: what it did is not kept on.
    pub(crate) async fn wake_held(
        self: &Arc<Self>,
        one: &tokio::sync::MutexGuard<'_, ()>,
        wake: &mut Wake,
        prompt: String,
    ) -> Result<String> {
        self.wake_held_for(NeededBy::Background, one, wake, prompt).await
    }

    /// `wake_held`, for what the person may be waiting for (`by`).
    pub(crate) async fn wake_held_for(
        self: &Arc<Self>,
        by: NeededBy,
        _one: &tokio::sync::MutexGuard<'_, ()>,
        wake: &mut Wake,
        prompt: String,
    ) -> Result<String> {
        let job = wake.job();
        let era = self.back_era();
        self.state.doing.lock().unwrap().back = Some(job);
        let _done = self.awake(false);
        let routine = match &wake.task {
            Task::Routine(d) => Some(d.era),
            _ => None,
        };
        let stop = async {
            tokio::select! {
                () = self.state.back.stops.wait(era) => {}
                () = async {
                    match routine {
                        Some(began) => self.state.routine_stops.wait(began).await,
                        None => std::future::pending().await,
                    }
                } => {}
            }
        };
        let mut result = self.run_wake(wake, prompt, by, stop).await;
        if self.back_stopped(era) {
            result = Err(anyhow::anyhow!("已停止：管家的同意撤回了，或数据删除了"));
        }
        // A routine says how each time went in its own history.
        if job != Job::Routine {
            self.note_failure(job, result.as_ref().err());
        }
        result
    }

    /// Run `wake` with `prompt` in a process of its own, in no lane: what a background wake runs, and a
    /// preview of a collection. It ends once `stop` is over, and waits for the model's provider as long as
    /// who it is for (`by`) does. Its last words come back.
    pub(crate) async fn run_wake(
        self: &Arc<Self>,
        wake: &mut Wake,
        prompt: String,
        by: NeededBy,
        stop: impl Future<Output = ()>,
    ) -> Result<String> {
        // Read once the wake begins: the person may have withdrawn consent meanwhile. One
        // withdrawn after this stops it.
        let settings = self.steward_set_up()?;
        let key = self.steward_key(&settings)?;
        let app = self.clone();
        let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar(by)).await??;
        let l = self.k.language();
        let (system, tools) = match &wake.task {
            Task::Collect(c) => (self.collect_system(c, &settings, l)?, c.definitions(l)),
            _ => self.steward_system(wake.job(), &settings, l).await?,
        };
        let start = self
            .sidecar_start(
                &settings,
                &key,
                json!({
                    "system": system,
                    "prompt": prompt,
                    "tools": tools,
                    // How a context past the model's window is folded into a summary.
                    "compaction": prompts::compaction(l, false),
                    "patience": by.patience().map(crate::sidecar::patience),
                }),
            )
            .await;
        let mut talk = WakeTalk { app: self, wake, by, l };
        self.run_sidecar(&dir, &start, &mut talk, stop, &settings, l).await
    }

    /// Keep how the last `job` went: what went wrong and when, or nothing once one went well.
    pub(crate) fn note_failure(&self, job: Job, e: Option<&anyhow::Error>) {
        let mut failure = self.state.failure.lock().unwrap();
        match e {
            None => failure.remove(&job),
            Some(e) => {
                failure.insert(job, crate::Failure { at: now_ms(), error: Arc::new(janus_base::problem::copied(e)) })
            }
        };
    }

    /// The system prompt of a run doing `job` and the tools it is given: who the steward is, the
    /// sources, who the person is in their accounts, the projects when it may hand work off, and what
    /// to do with the follow-ups when it may keep them. A wake of its own is told the time and the
    /// follow-ups here too. The conversation's agent stays, so its prompt holds the same from run to
    /// run, for the model server to read from its cache; what changes goes with each run
    /// (`conversation_now`).
    pub(crate) async fn steward_system(
        self: &Arc<Self>,
        job: Job,
        settings: &crate::Settings,
        l: janus_base::lang::Lang,
    ) -> Result<(String, Value)> {
        let c = self.k.clock();
        let sources = self.k.db.list::<Source>()?;
        let conversation = job.may_use(tools::Purpose::Conversation);
        let now = (!conversation).then(|| c.now_line());
        let mut system = prompts::system(l, settings.name(), &sources, now.as_deref());
        // Who the person is in their accounts, to tell them from others mentioning them.
        let me: Vec<String> = self.steward_me(settings)?.into_iter().map(|(m, _)| m).collect();
        if !me.is_empty() {
            system.push_str(&tr!(
                l,
                "\n\n用户在各处的名字和地址：{}",
                "\n\nThe person's names and addresses: {}",
                me.join(", ")
            ));
        }
        if conversation {
            system.push_str(&prompts::earlier(l));
            system.push_str(&prompts::now_told(l));
        }
        let hands_off = job.may_use(tools::Purpose::Project);
        if hands_off {
            system.push_str("\n\n");
            system.push_str(&self.projects_prompt(settings, l)?);
        }
        if job.may_use(tools::Purpose::Routine) {
            system.push_str(&crate::routines::conversation_prompt(l));
        }
        // What it may keep true: every wake that may change or close a follow-up sees them all.
        if job.may_use(tools::Purpose::Keep) {
            system.push_str(&prompts::follow_ups(l));
            if !conversation {
                system.push_str(&self.follow_ups_text(l)?);
            }
        }
        // The projects a new follow-up may name, where the projects' prompt does not list them.
        if job.may_use(tools::Purpose::FollowUp) && !hands_off {
            system.push_str(&self.follow_up_projects(l)?);
        }
        let mut tools = tools::definitions(
            l,
            job,
            tools::Given {
                looks: self.has_source_tools(),
                folders: self.tidies_any()?,
                channels: !self.k.db.channel_links()?.is_empty(),
            },
        );
        if let Value::Array(all) = &mut tools {
            if job.may_use(tools::Purpose::Library) {
                all.extend(self.library_definitions(l).await?);
            }
            if job.may_use(tools::Purpose::Shell) {
                all.push(super::shell::shell_definition(l));
            }
        }
        Ok((system, tools))
    }

    /// How things stand as a run of the conversation begins, for its agent (`prompts::now`): the
    /// time, where what it dispatched and the chats it started stand, so it knows without a tool, the
    /// follow-ups, the routines and the wiki pages the person's `words` name; and those pages' paths.
    pub(super) fn conversation_now(&self, words: &str, l: janus_base::lang::Lang) -> Result<(String, Vec<String>)> {
        let mut stands = self.projects_now(l)?;
        stands.push_str(&self.follow_ups_text(l)?);
        stands.push_str(&self.routines_text(l)?);
        stands.push_str(&self.files_not_gone(l)?);
        let (named, pages) = self.named_pages(words, l).unwrap_or_else(|e| {
            janus_base::config::log(format!("管家没能按名字找 Wiki 的页：{e:#}"));
            Default::default()
        });
        stands.push_str(&named);
        Ok((prompts::now(l, &self.k.clock().now_line(), &stands), pages))
    }

    /// What the conversation's agent folded its context into (`summary`, reaching the message
    /// `through`): kept, for the agent started next to go on from; as a tool writes, only while
    /// the consent holds. A wake of its own has no conversation: its folds end with it.
    pub(crate) fn keep_steward_summary(&self, summary: &str, through: Option<&str>) {
        let _acting = self.state.acting.lock().unwrap();
        if !self.steward_settings().is_ok_and(|s| self.steward_ready(&s)) {
            return;
        }
        match self.k.db.keep_summary(summary, through, now_ms()) {
            Ok(true) => self.steward_changed(),
            Ok(false) => {}
            Err(e) => janus_base::config::log(format!("管家的对话摘要没有存下：{e:#}")),
        }
    }

    /// Delete a brief the person no longer wants; its activity row stays, so today's is not
    /// written again. Whether there was one.
    pub fn drop_steward_brief(&self, id: &str) -> Result<bool> {
        let dropped = self.k.db.drop_brief(id)?;
        if dropped {
            self.steward_changed();
        }
        Ok(dropped)
    }

    /// The person looked at brief or draft `id`: it and those before it are not new any more.
    pub fn see_brief(&self, id: &str) -> Result<()> {
        if crate::store::routines::RoutineDb::brief_seen(&self.k.db, id)? {
            self.steward_changed();
        }
        Ok(())
    }

    /// Clear the conversation: its messages are deleted and no later answer is given them as
    /// history. What the steward kept from it (the wiki, follow-ups, routines and their drafts) and the briefs stay. Not while it
    /// is answering, or the answer would come back to a cleared conversation.
    pub fn clear_steward_messages(&self) -> Result<Value> {
        {
            // Under `doing`'s lock, as an answer begins (`conversation_run`): it begins before and
            // this waits for it, or this comes first and it finds its message gone.
            let doing = self.state.doing.lock().unwrap();
            if doing.front.is_some() {
                bail!("它正在回复，等回完再清空");
            }
            self.k.db.clear_conversation()?;
            let layout = &self.k.cfg.layout;
            for kept in [layout.steward_images(), layout.steward_files(), layout.steward_outgoing()] {
                janus_base::layout::remove(&kept);
            }
        }
        // Its agent ends with it: the next message begins anew.
        self.end_steward_conversation();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person writes to the steward in the app, maybe with pictures (`images`, as a run's
    /// message takes them: any refused refuses the message): kept and in line for its answer, which
    /// comes into the conversation once written. An error means it was not kept.
    pub fn steward_message(self: &Arc<Self>, ask: MessageAsk) -> Result<Value> {
        let said = self.keep_said(ask)?;
        let id = said.id.clone();
        self.answer_in_app(said);
        Ok(json!({ "id": id }))
    }

    /// Keep what the person writes in the app, waiting for its answer, once the steward can answer at all.
    pub(crate) fn keep_said(&self, ask: MessageAsk) -> Result<Message> {
        self.steward_set_up()?;
        let images = janus_model::attachments::decode(&ask.images)?;
        let mut said = Self::steward_said(&ask.text, Via::App, images.len()).context("消息是空的")?;
        said.images = self.keep_steward_images(&said.id, images.into_iter().map(|(c, _)| c).collect())?;
        self.k.db.said_in_app(&said)?;
        self.steward_changed();
        Ok(said)
    }

    /// Put `said`, kept, in line for its answer, and note when it gets none: the error shows on the
    /// page (`note_failure`), and under the message that it was not answered.
    pub(crate) fn answer_in_app(self: &Arc<Self>, said: Message) -> tokio::task::JoinHandle<Result<Option<Answer>>> {
        let asked = self.steward_ask(&said, || true, None, PATIENCE);
        let app = self.clone();
        tokio::spawn(async move {
            let answer = asked.answer().await;
            if let Err(e) = &answer {
                janus_base::config::log(format!("应用里的一句没有回答：{e:#}"));
                let noted = app.k.db.set_outbox(&said.id, Via::App, Delivery::Failed, now_ms());
                janus_base::config::logged(noted, "an unanswered message not noted");
                app.steward_changed();
            }
            answer
        })
    }

    /// What the person said `via` the app or a channel, as a message of the conversation to keep,
    /// what else came in it (`more` things: pictures, files, words passed on) kept after; none when it has
    /// neither words nor any of these.
    pub(crate) fn steward_said(text: &str, via: Via, more: usize) -> Option<Message> {
        let text = text.trim();
        (!text.is_empty() || more > 0).then(|| Message {
            id: new_id("u"),
            kind: MessageKind::User,
            text: text.to_string(),
            at: now_ms(),
            via,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        })
    }

    /// Keep the checked pictures of message `id` in its folder, in order.
    pub(crate) fn keep_steward_images(&self, id: &str, images: Vec<Checked>) -> Result<Vec<Picture>> {
        if images.is_empty() {
            return Ok(vec![]);
        }
        let dir = self.k.cfg.layout.steward_images().join(id);
        std::fs::create_dir_all(&dir)?;
        let mut out = vec![];
        for (i, c) in images.into_iter().enumerate() {
            let file = format!("{}.{}", i + 1, c.ext);
            std::fs::write(dir.join(&file), &c.bytes)?;
            out.push(Picture { file, mime_type: c.mime.into(), size: c.bytes.len() as u64 });
        }
        Ok(out)
    }

    /// The `n`th picture (from 1) of message `id`, its type and bytes: only a file the message
    /// names, read from its own folder.
    pub fn steward_image(&self, id: &str, n: usize) -> Result<Option<(&'static str, Vec<u8>)>> {
        let Some(m) = self.k.db.message(id)? else { return Ok(None) };
        let Some(p) = n.checked_sub(1).and_then(|i| m.images.get(i)) else { return Ok(None) };
        if p.file.contains(['/', '\\']) || p.file.starts_with('.') {
            return Ok(None);
        }
        let Ok(bytes) = std::fs::read(self.k.cfg.layout.steward_images().join(&m.id).join(&p.file)) else {
            return Ok(None);
        };
        Ok(janus_model::attachments::sniff(&bytes).map(|(mime, _)| (mime, bytes)))
    }

    /// The pictures of `m` as pi's image content, read back and checked again; one gone or
    /// changed is left out.
    pub(crate) fn steward_images_of(&self, m: &Message) -> Vec<Value> {
        let dir = self.k.cfg.layout.steward_images().join(&m.id);
        m.images
            .iter()
            .filter_map(|p| {
                let bytes = std::fs::read(dir.join(&p.file)).ok()?;
                let c = janus_model::attachments::check(bytes, 1).ok()?;
                Some(json!({ "type": "image", "mimeType": c.mime, "data": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &c.bytes) }))
            })
            .collect()
    }

    /// Try the model settings with one short answer, in a process of its own with no tools: the
    /// answer, and how long it took, to the tenth of a second, so the person sees how fast the
    /// model is. An error that may pass is said at once too, not waited out: the person is there to try
    /// again. Neither lane waits for it, and what went wrong is only said here.
    pub async fn test_steward(self: &Arc<Self>) -> Result<Value> {
        let l = self.k.language();
        let settings = self.steward_set_up()?;
        let key = self.steward_key(&settings)?;
        let start = std::time::Instant::now();
        let app = self.clone();
        let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar(NeededBy::Person)).await??;
        let line =
            self.sidecar_start(&settings, &key, json!({ "system": "", "prompt": prompts::test(l), "tools": [] })).await;
        let text = self.run_sidecar(&dir, &line, &mut NoTools, std::future::pending(), &settings, l).await?;
        let secs = start.elapsed().as_secs_f64();
        Ok(json!({ "reply": text, "took": tr!(l, "用时 {secs:.1} 秒", "took {secs:.1} s") }))
    }

    /// Every minute: commit what the person wrote in the wiki elsewhere, remind of the follow-ups
    /// due, and queue what the background is to do (`back`), never waiting for it: settle the
    /// conflicts with the person's Git repository when some wait and nothing else is queued; fold
    /// back the copies named with their kind once after the service starts; today's brief once it
    /// is due (a look over what came in, then the ask); else the routines due (`routines`) and, with nothing queued, revisit the wiki
    /// once a night, or look over what came in once the person's interval has passed. Each is due by
    /// what is on record (`janus_kernel::when`), so a restart begins none of them over.
    pub async fn steward_tick(self: &Arc<Self>) -> Result<()> {
        use super::back::BackJob;
        // What the person wrote in their own editor becomes theirs once they leave it a while.
        janus_base::config::logged(self.sync_wiki(), "wiki not committed");
        let Ok(s) = self.steward_set_up() else { return Ok(()) };
        self.remind_due_follow_ups()?;
        janus_base::config::logged(self.tell_troubles(), "looking at how Janus itself is");
        janus_base::config::logged(self.tell_chats_read(), "telling that chats and runs are read");
        janus_base::config::logged(self.tell_files_sent(), "telling that files go through the chat apps");
        self.settle_sending_drafts()?;
        let idle = self.back_idle();
        // Conflicts with the person's repository hold its sync back: settled before anything else.
        if idle && self.merge_due() {
            self.queue_back(BackJob::Merge);
            return Ok(());
        }
        // Copies an earlier version made are folded back once it starts, not left until night.
        if !self.state.kind_copies_folded.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.queue_back(BackJob::FoldCopies);
        }
        if self.brief_due(&s)?.is_some() {
            self.queue_back(BackJob::Brief);
            return Ok(());
        }
        for n in self.routines_due()? {
            self.queue_back(BackJob::Routine { n });
        }
        if !idle {
            return Ok(());
        }
        if self.revisit_due(&s)?.is_some() {
            self.queue_back(BackJob::Revisit);
            return Ok(());
        }
        if self.look_due(&s)?.is_some() {
            self.queue_back(BackJob::Organize { folder: None });
        }
        Ok(())
    }

    /// When the next look over what came in is due: an interval after the last one made or tried,
    /// whoever asked for the one made, so a restart does not move it. One missed (Janus stopped, the
    /// Mac asleep) is due at once, once however many were missed; one that failed or was cut off is
    /// due again at once when Janus is opened, once (`janus_kernel::when`). None before any was
    /// made or tried: the first comes at once and goes a month back, so the person sees who it
    /// thinks they are without waiting.
    pub(crate) fn next_look(&self, s: &crate::Settings) -> Result<Option<i64>> {
        let tried = self.k.db.last_tried(Timed::Organize)?;
        let every = i64::from(s.organize_minutes) * 60 * 1000;
        Ok(self.k.opening.slot_every(every, self.k.db.last_look()?, tried.as_ref()))
    }

    /// The look to begin now, when it is due.
    pub(crate) fn look_due(&self, s: &crate::Settings) -> Result<Option<Try>> {
        let slot = self.next_look(s)?.unwrap_or_else(now_ms);
        let tried = self.k.db.last_tried(Timed::Organize)?;
        Ok(self.k.opening.due(slot, self.k.db.last_look()?, tried.as_ref()))
    }

    /// Whether background work `what`, which came to nothing, is done once more when Janus is
    /// opened: not when it was made up for, nor when a later one went well.
    pub(crate) fn once_more(&self, what: Timed, s: &crate::Settings) -> Result<bool> {
        let tried = self.k.db.last_tried(what)?;
        let (slot, done) = match what {
            Timed::Brief => (self.brief_slot(s)?, None),
            Timed::Revisit => {
                let (midnight, minute) = self.k.clock().today();
                (Some(revisit_slot(midnight, minute, s.revisit_at)), self.last_revisit()?)
            }
            Timed::Organize => {
                let done = self.k.db.last_look()?;
                (tried.filter(|t| done.is_none_or(|at| at < t.at)).map(|t| t.slot), done)
            }
        };
        Ok(slot.is_some_and(|slot| self.k.opening.would_be_due(slot, done, tried.as_ref())))
    }

    /// Where the next look over what came in reads from: up to where the last one that went
    /// well read; none before the first.
    pub(crate) fn organized_until(&self) -> Result<Option<i64>> {
        Ok(self.k.db.latest_activity(ActivityKind::Organized)?.and_then(|e| match e.data {
            ActivityData::Organized(o) => Some(o.until),
            _ => None,
        }))
    }

    /// The person asks it to organize what came in now (「现在归纳」), not at the next interval:
    /// since the last look (a month back before the wiki has been made).
    pub fn steward_organize_now(self: &Arc<Self>) -> Result<Value> {
        self.organize_now(None)
    }

    /// The person asks it to tidy folder source `id` now (「现在收拾」), from its card: the
    /// steward proposes a tidy plan for it in an organizing pass, which takes in what came in
    /// since the last one too, as the folder's turn at its interval does.
    pub fn steward_tidy_now(self: &Arc<Self>, id: &str) -> Result<Value> {
        let source = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
        if source.tidy() == crate::TidyEvery::Off {
            bail!("先在这个文件夹上选每天或每周收拾");
        }
        self.organize_now(Some(source.id))
    }

    /// Organize what came in now, with folder source `folder`'s tidy plan when there is one. It
    /// is queued for the background, right after the job under way, and the page follows it through the
    /// steward's events: a look can take longer than a request waits.
    fn organize_now(self: &Arc<Self>, folder: Option<String>) -> Result<Value> {
        self.steward_set_up()?;
        self.queue_back_now(super::back::BackJob::Organize { folder });
        Ok(json!({ "ok": true }))
    }

    /// Look over what came in since the last look that went well (a month back before the
    /// first), with folder `folder`, or else the first folder due.
    pub(crate) async fn organize_since_last(self: &Arc<Self>, folder: Option<String>) -> Result<()> {
        let until = self.organized_until()?;
        let since = until.unwrap_or_else(|| now_ms() - FIRST_LOOK_MS);
        let mut folder = folder;
        while let Looked::CutShort { folder: left } = self.steward_organize(since, until.is_none(), folder).await? {
            folder = left;
        }
        Ok(())
    }

    /// When the wiki was last revisited; none in the last month.
    fn last_revisit(&self) -> Result<Option<i64>> {
        let since = now_ms() - FIRST_LOOK_MS;
        Ok(self
            .k
            .db
            .activity_between(since, i64::MAX)?
            .iter()
            .filter(|e| e.kind() == ActivityKind::Revisited)
            .map(|e| e.at)
            .max())
    }

    /// Tonight's revisit to begin now, when it is due, and since when to look: once a night, from
    /// the time the person picked (`Settings::revisit_at`, 03:00 unless changed), when the wiki
    /// changed between the last revisit (a day back before the first) and that night. Missed, failed
    /// or cut off, it is made up for once when Janus is opened (`janus_kernel::when`).
    pub(crate) fn revisit_due(&self, s: &crate::Settings) -> Result<Option<(Try, i64)>> {
        let (midnight, minute) = self.k.clock().today();
        self.revisit_due_for(revisit_slot(midnight, minute, s.revisit_at))
    }

    /// `revisit_due` for the revisit of `night` (that night's revisit time).
    pub(crate) fn revisit_due_for(&self, night: i64) -> Result<Option<(Try, i64)>> {
        let last = self.last_revisit()?;
        let tried = self.k.db.last_tried(Timed::Revisit)?;
        let Some(due) = self.k.opening.due(night, last, tried.as_ref()) else { return Ok(None) };
        // Nothing to revisit that night: not asked of git again every minute.
        if *self.state.revisit_needless.lock().unwrap() == Some(night) {
            return Ok(None);
        }
        let store = self.wiki();
        let since = last.unwrap_or(night - DAY_MS);
        if !store.exists() || store.log_between(since, night).is_empty() {
            *self.state.revisit_needless.lock().unwrap() = Some(night);
            return Ok(None);
        }
        Ok(Some((due, since)))
    }

    /// Revisit the wiki as it is, what changed since `since` first: fold back the copies named with
    /// their kind (`fold_kind_copies`), then wake the agent to merge what
    /// says the same, update or retract what went stale, link what is related and keep the open
    /// follow-ups true, with Janus's checks. Logged, and appended to `log.md` even when nothing
    /// needed changing.
    pub async fn steward_revisit(self: &Arc<Self>, since: i64) -> Result<()> {
        let l = self.k.language();
        let c = self.k.clock();
        let started = now_ms();
        let heading = tr!(l, "{} 回看", "{} revisit", c.format(started, "%Y-%m-%d %H:%M"));
        let era = self.back_era();
        let one = self.state.busy.lock().await;
        let mut wake = Wake::new(Task::Revisit, None, None);
        self.fold_kind_copies(&mut wake, l);
        let prompt =
            prompts::revisit(l, &c.format(since, "%Y-%m-%d %H:%M"), &crate::wiki::me_name(l), &self.wiki_lint(l));
        let woke = self.wake_held(&one, &mut wake, prompt).await;
        // Written as a tool writes, under `acting`: nothing once the background was stopped.
        let _acting = self.state.acting.lock().unwrap();
        if self.back_stopped(era) {
            return woke.map(drop);
        }
        let lines =
            self.append_wiki_lines(&wake, &heading, &woke, Some(tr!(l, "没有要改的", "Nothing needed changing")))?;
        drop(one);
        woke?;
        self.k.db.add_activity(&Activity::new(
            ActivityData::Revisited(RevisitedLog { changed: lines }),
            None,
            now_ms(),
        ))?;
        self.steward_changed();
        Ok(())
    }

    /// Append what wake `wake` did to the wiki to `log.md` under `heading`, or `nothing` when it
    /// changed nothing and that is worth a line: how many lines it did.
    fn append_wiki_lines(
        &self,
        wake: &Wake,
        heading: &str,
        woke: &Result<String>,
        nothing: Option<String>,
    ) -> Result<usize> {
        let lines = wake.wiki_log(self.k.language());
        let written = match (lines.is_empty(), &nothing, woke) {
            (false, _, _) => lines.clone(),
            (true, Some(n), Ok(_)) => vec![n.clone()],
            _ => vec![],
        };
        if !written.is_empty() {
            let _wiki = self.state.wiki.lock().unwrap();
            self.wiki().append_log(heading, &written)?;
        }
        self.steward_changed();
        Ok(lines.len())
    }

    /// Look over what came in since `since` (the `first` look, a month back, marks no page new to
    /// the person), at most `LOOK_MAX` items, with folder source `folder` or else the first folder
    /// due to be tidied: collect, then, when there is anything, wake the agent to note what the
    /// person must follow up, keep the wiki up to date and propose a plan for the folder. Logged,
    /// and appended to the wiki's `log.md` with the pages it let be. A look that failed
    /// leaves where the next reads from, so that one reads the same again, with the same folder.
    /// So does one cut short because the person deleted a session it had in hand
    /// (`Looked::CutShort`): what it wrote before that stays.
    pub(crate) async fn steward_organize(
        self: &Arc<Self>,
        since: i64,
        first: bool,
        folder: Option<String>,
    ) -> Result<Looked> {
        let started = now_ms();
        let era = self.back_era();
        self.collect_steward(SourceKind::ALL, Pace::Now).await?;
        let l = self.k.language();
        let c = self.k.clock();
        // New is what came in since (when collected), not what happened since: a file copied
        // with its old date, a notification read after the service was down, are new too.
        let look = self.k.db.items_to_look(since, LOOK_MAX)?;
        let until = look.until.unwrap_or_else(now_ms);
        let folder = match folder {
            Some(id) => Some(id),
            None => self.tidy_due()?,
        };
        let folder = match folder.map(|id| (self.tidy_part(&id, &c, l), id)) {
            Some((Ok(part), _)) => Some(part),
            // A folder that cannot be listed (gone, no access) waits for its next period; its
            // card says what went wrong in collecting it.
            Some((Err(e), id)) => {
                janus_base::config::log(format!("管家没能看文件夹 {id}：{e:#}"));
                self.tidy_unlisted(&id)?;
                None
            }
            None => None,
        };
        if look.items.is_empty() && folder.is_none() {
            // Nothing to look at is not a failure to look: it was made, and is noted as one.
            self.note_failure(Job::Organize, None);
            let _acting = self.state.acting.lock().unwrap();
            if !self.back_stopped(era) {
                self.k.db.note_nothing(ActivityData::NothingNew(crate::store::activity::NothingNewLog {}), now_ms())?;
                self.steward_changed();
            }
            return Ok(Looked::Over);
        }
        let prompt = prompts::organize(l, &c.format(since, "%Y-%m-%d %H:%M"), &crate::wiki::me_name(l))
            + &tools::items_text(self, &look.items, look.more, l)?
            + folder.as_ref().map(|f| f.prompt.as_str()).unwrap_or_default();
        let heading = c.format(started, "%Y-%m-%d %H:%M");
        let one = self.state.busy.lock().await;
        // A copy named with its kind would take what this look writes for the page it copies.
        self.fold_kind_copies(&mut Wake::new(Task::Revisit, None, None), l);
        let mut wake = Wake::new(Task::Organize { first_look: first }, None, None);
        wake.note_seen(&look.items);
        let woke = self.wake_held(&one, &mut wake, prompt).await;
        // Written as a tool writes, under `acting`: nothing once the background was stopped, so
        // a look whose consent was withdrawn, or whose data was forgotten, leaves no `Organized`.
        let _acting = self.state.acting.lock().unwrap();
        if self.back_stopped(era) {
            return woke.map(|_| Looked::Over);
        }
        if wake.lost(&self.k.db)? {
            // The pages it let be may be named for what was deleted.
            wake.skipped.clear();
        }
        self.append_wiki_lines(&wake, &heading, &woke, None)?;
        drop(one);
        woke?;
        if wake.cut_short {
            // A plan proposed already stands; else the folder goes along again.
            let folder = folder.filter(|_| wake.planned.is_none()).map(|f| f.source);
            return Ok(Looked::CutShort { folder });
        }
        if let Some(f) = &folder {
            self.tidy_looked(f, &wake)?;
        }
        // Read up to where this look's items end: the next reads on from there. A look that
        // failed leaves it, and the next tries the same again.
        let count = look.items.len();
        self.k.db.add_activity(&Activity::new(
            ActivityData::Organized(OrganizedLog { since, until, count }),
            None,
            now_ms(),
        ))?;
        self.steward_changed();
        Ok(Looked::Over)
    }

    /// Collect the sources of `kinds`, while the steward is set up: notifications every minute,
    /// the others at their pace, each connector once it is due. The accounts a model reads wait
    /// for their place among what Janus does on its own; what is read by fixed rules does not.
    /// Notifications' words past their 30 days are cleared first, set up or not.
    pub async fn steward_collect_tick(self: &Arc<Self>, kinds: &[SourceKind]) -> Result<()> {
        if kinds.contains(&SourceKind::Notifications) {
            self.expire_steward_notifications()?;
        }
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            return Ok(());
        }
        self.collect_by_rules(kinds, Pace::WhenDue).await?;
        if kinds.contains(&SourceKind::Connector)
            && !self.accounts_due(None, Pace::WhenDue)?.is_empty()
            && let Some(waiting) = self.k.queue_auto(janus_kernel::auto::Work::Collect)
            && let Some(_place) = waiting.turn().await
        {
            self.collect_and_note_accounts(Pace::WhenDue).await?;
        }
        Ok(())
    }
}

/// How a look over what came in ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Looked {
    /// It is over: it went well, or was stopped.
    Over,
    /// The person deleted a session it had in hand, so it wrote no more: what is left is looked
    /// over again, with `folder` still to be tidied.
    CutShort { folder: Option<String> },
}

/// A run with no tools: a test of the model settings.
struct NoTools;

impl crate::sidecar::Talk for NoTools {
    async fn tool(&mut self, name: &str, _args: &Value) -> (String, bool) {
        (format!("no tool {name}"), true)
    }
}

impl Steward {
    /// The line that starts a sidecar: the model as settings `s` name it (its API, where
    /// requests go, the model, its key, how hard it thinks and the levels it takes, found first
    /// when not known yet: `levels_for`), then the wake's own fields in `rest`. Every sidecar
    /// starts from it, so each asks the model alike.
    pub(super) async fn sidecar_start(&self, s: &crate::Settings, key: &str, rest: Value) -> Value {
        let mut start = json!({
            "type": "start",
            "api": s.api,
            "baseUrl": s.endpoint(),
            "model": s.model,
            "key": key,
            "thinking": s.thinking,
        });
        if let Some(levels) = self.levels_for(s).await {
            start["levels"] = json!(levels);
        }
        if let (Some(start), Value::Object(rest)) = (start.as_object_mut(), rest) {
            start.extend(rest);
        }
        start
    }
}
