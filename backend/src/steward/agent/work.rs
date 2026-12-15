//! What the steward's agent is at and what the person does with what it did. Two lanes run at
//! once: the conversation's agent, which stays and answers the person and the daily ask for a
//! brief (`conversation`), and the background, one short session of the agent at a time: a look
//! over what came in (with a folder due to be tidied), the nightly revisit of the wiki, a
//! collection from the connected accounts (`collect`), or settling the wiki's conflicts. Neither
//! lane waits for the other.
//!
//! Notifications are collected every minute (macOS keeps them only a while), the other local
//! sources at their own pace, the connected accounts as each is due, and all of them before a
//! look.
//!
//! The person's action: undo a logged action (a page of the wiki put back, a follow-up taken back
//! or reopened, a run dispatched stopped, a folder's plan put back).
// @project-doc docs/domains/20261202-steward.md#wakes

use crate::app::App;
use crate::attachments::Checked;
use crate::base::lang::tr;
use crate::base::util::{new_id, now_ms};
use crate::steward::agent::{prompts, tools};
use crate::steward::store::activity::{Activity, ActivityData, ActivityKind, OrganizedLog, PassedTo, RevisitedLog};
use crate::steward::store::teams::DispatchTarget;
use crate::steward::store::{Message, MessageKind, Picture, Via};
use crate::steward::{Source, SourceKind};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::sync::Arc;

/// How often folders, session records and notes are collected while the steward is set up.
pub const COLLECT_EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// The steward's minute: how often it looks whether its brief, a look or the nightly revisit is
/// due, reads the notifications (macOS drops them soon) and the calendar and reminders when due,
/// and collects the connected accounts that are due.
pub const TICK: std::time::Duration = std::time::Duration::from_secs(60);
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
pub(in crate::steward) const LOOK_MAX: usize = 60;

/// What undoing activity rows needs to know of the wiki (`App::undo_look`).
pub(in crate::steward) struct UndoLook {
    latest: std::collections::HashMap<String, String>,
    pending: Vec<String>,
}

/// What the agent is at.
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
}

impl Job {
    /// Whether this wake may use a tool for `p`. The conversation's agent has one set of tools
    /// whatever it answers, changing only with what the person allows (`tools::definitions`);
    /// each background wake has what its end needs.
    // @project-doc docs/domains/20261202-steward.md#tools
    pub fn may_use(self, p: tools::Purpose) -> bool {
        use tools::Purpose::*;
        match self {
            Job::Reply | Job::Brief => !matches!(p, Skip | Merge | Collect),
            Job::Organize => !matches!(p, Team | Merge | Collect | Library | Shell),
            Job::Revisit => matches!(p, Read | Wiki | Keep),
            Job::Collect => p == Collect,
            Job::Merge => matches!(p, Read | Merge),
        }
    }
}

/// What each lane is at: the conversation's agent, and the background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Doing {
    pub front: Option<Job>,
    pub back: Option<Job>,
}

impl Doing {
    /// Whether `job` is under way.
    pub fn at(&self, job: Job) -> bool {
        self.front == Some(job) || self.back == Some(job)
    }
}

/// The minute of the day the nightly revisit is due: 03:00, Janus's time.
pub const REVISIT_MINUTE: i64 = 3 * 60;

/// The night whose revisit is due by now: today's 03:00 once it has come, else yesterday's
/// (`midnight` and `minute` of today).
pub fn revisit_slot(midnight: i64, minute: i64) -> i64 {
    let at = midnight + REVISIT_MINUTE * 60 * 1000;
    if minute >= REVISIT_MINUTE { at } else { at - DAY_MS }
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
/// tools, and read back once it ends. Nothing of it is on `App`, so a wake that fails or is
/// stopped half way leaves nothing to the next.
pub(crate) struct Wake {
    pub job: Job,
    /// The message it will write (its reply or brief): what it logs carries it as `by`, so the
    /// page can say what each brief and reply did.
    pub by: Option<String>,
    /// The person's newest message it answers: what it passes on to a team carries their words
    /// (`teams`).
    pub said: Option<Message>,
    /// The items it read: the only ones it may cite in the wiki. The conversation's agent keeps
    /// them from one run to the next, until the conversation is cleared.
    pub read: std::collections::HashSet<String>,
    /// The calls it made and what they answered: one that goes round in circles is refused.
    pub repeats: crate::steward::agent::loops::Repeats,
    /// The connectors it looked into, and how many times each.
    pub looked: Vec<crate::steward::store::Looked>,
    /// The wiki pages (paths) given its run because the person's words name them
    /// (`App::named_pages`): the answer kept next lists them.
    pub pages: Vec<String>,
    /// Whether it is the first look over what came in, a month back: the pages it writes are not
    /// marked new to the person, or every page would be.
    pub first_look: bool,
    /// What it did to the wiki, a line each (pages changed, pages let be and why): what a look
    /// appends to `log.md`.
    pub wiki_lines: Vec<String>,
    /// The plan it proposed: one a wake.
    pub planned: Option<String>,
    /// The conflicts a merge wake settles, and what it picked so far.
    pub merging: Option<crate::steward::wiki::merge::Merging>,
    /// The connectors a collection reads, what their tools returned, and what it kept and left.
    pub collecting: Option<crate::steward::connectors::collect::Collecting>,
}

impl Wake {
    pub(crate) fn new(job: Job, by: Option<String>, said: Option<Message>) -> Wake {
        Wake {
            job,
            by,
            said,
            read: Default::default(),
            repeats: Default::default(),
            looked: vec![],
            pages: vec![],
            first_look: false,
            wiki_lines: vec![],
            planned: None,
            merging: None,
            collecting: None,
        }
    }
}

/// A wake's tool calls, answered by the steward's tools.
struct WakeTalk<'a> {
    app: &'a Arc<App>,
    wake: &'a mut Wake,
    l: crate::base::lang::Lang,
}

impl crate::steward::sidecar::Talk for WakeTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        self.app.steward_tool(self.wake, name, args, self.l).await
    }

    fn stuck(&self) -> bool {
        self.wake.repeats.stuck()
    }
}

impl App {
    /// A wake began in the front lane (`front`) or the background, already noted in `doing`: the
    /// page hears of it now, and once it ends, however it ends, its lane is at nothing.
    pub(in crate::steward) fn awake(self: &Arc<Self>, front: bool) -> crate::steward::held::Raised {
        self.steward_changed();
        let app = self.clone();
        crate::steward::held::Raised::on_drop(move || {
            {
                let mut doing = app.steward.doing.lock().unwrap();
                match front {
                    true => doing.front = None,
                    false => doing.back = None,
                }
            }
            app.steward_changed();
        })
    }

    /// Run one background wake (`wake`: its job and what it keeps) with `prompt`, its lock
    /// (`busy`) already held: one at a time, beside the conversation's agent. Its last words
    /// come back. Stopping the background (`stop_back`) ends it, and it comes back an error even
    /// when it ended by itself just then: what it did is not kept on.
    pub(in crate::steward) async fn wake_held(
        self: &Arc<Self>,
        _one: &tokio::sync::MutexGuard<'_, ()>,
        wake: &mut Wake,
        prompt: String,
    ) -> Result<String> {
        let job = wake.job;
        let era = self.back_era();
        self.steward.doing.lock().unwrap().back = Some(job);
        let _done = self.awake(false);
        let mut result = self.run_wake(wake, prompt, Some(&self.steward.back.stop)).await;
        if self.back_stopped(era) {
            result = Err(anyhow::anyhow!("已停止：管家的同意撤回了，或数据删除了"));
        }
        self.note_failure(job, result.as_ref().err());
        result
    }

    /// Run `wake` with `prompt` in a process of its own, in no lane: what a background wake runs,
    /// and a preview of a collection. `stop`, when told, ends it. Its last words come back.
    pub(in crate::steward) async fn run_wake(
        self: &Arc<Self>,
        wake: &mut Wake,
        prompt: String,
        stop: Option<&tokio::sync::Notify>,
    ) -> Result<String> {
        // Read once the wake begins: the person may have withdrawn consent meanwhile.
        let settings = self.steward_set_up()?;
        let key = self.steward_key(&settings)?;
        let app = self.clone();
        let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar()).await??;
        let l = self.language();
        let (system, tools) = match &wake.collecting {
            Some(c) => (self.collect_system(c, &settings, l)?, c.definitions(l)),
            None => self.steward_system(wake.job, &settings, l).await?,
        };
        let start = json!({
            "type": "start",
            "api": settings.api,
            "baseUrl": settings.endpoint(),
            "model": settings.model,
            "key": key,
            "system": system,
            "prompt": prompt,
            "tools": tools,
            // How a context past the model's window is folded into a summary.
            "compaction": prompts::compaction(l),
        });
        let mut talk = WakeTalk { app: self, wake, l };
        self.run_sidecar(&dir, &start, &mut talk, stop, &settings, l).await
    }

    /// Keep how the last `job` went: what went wrong and when, or nothing once one went well.
    /// An answer that went well clears the brief's too: both are the conversation's, on the same
    /// model, so the model works again, and today's brief is due once more.
    pub(in crate::steward) fn note_failure(&self, job: Job, e: Option<&anyhow::Error>) {
        let mut failure = self.steward.failure.lock().unwrap();
        match e {
            None if job == Job::Reply => {
                failure.remove(&Job::Brief);
                failure.remove(&job)
            }
            None => failure.remove(&job),
            Some(e) => failure.insert(
                job,
                crate::steward::Failure { at: now_ms(), error: Arc::new(crate::base::problem::copied(e)) },
            ),
        };
    }

    /// The system prompt of a run doing `job` and the tools it is given: who the steward is, the
    /// sources, now, who the person is in their accounts, the teams when it may reach them and
    /// the open follow-ups when it may keep them. Read anew for each run: the conversation's
    /// agent stays, and what it is told of now goes with each of its runs.
    pub(in crate::steward) async fn steward_system(
        self: &Arc<Self>,
        job: Job,
        settings: &crate::steward::Settings,
        l: crate::base::lang::Lang,
    ) -> Result<(String, Value)> {
        let c = self.clock();
        let sources = self.db.list::<Source>()?;
        let mut system = prompts::system(l, settings.name(), &sources, &c.now_line());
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
        let hands_off = job.may_use(tools::Purpose::Team);
        if hands_off {
            system.push_str("\n\n");
            system.push_str(&self.teams_prompt(settings, l)?);
            // Where what it dispatched and the chats it started stand, so it knows without a tool.
            system.push_str(&self.teams_prompt_tail(settings, l)?);
        }
        // What it may keep true: every wake that may change or close a follow-up sees them all.
        if job.may_use(tools::Purpose::Keep) {
            system.push_str(&self.follow_ups_text(l)?);
        }
        // The teams a new follow-up may name, where the teams' prompt does not list them.
        if job.may_use(tools::Purpose::FollowUp) && !hands_off {
            system.push_str(&self.follow_up_teams(l)?);
        }
        let mut tools = tools::definitions(l, job, self.has_source_tools(), self.tidies_any()?);
        if let Value::Array(all) = &mut tools {
            // The library's, while the person lets it use the library; the shell, while they let it
            // run commands.
            let shell = job.may_use(tools::Purpose::Shell) && settings.shell;
            if job.may_use(tools::Purpose::Library) && settings.library {
                all.extend(self.library_definitions(l, shell).await?);
            }
            if shell {
                all.push(super::shell::shell_definition(l));
            }
        }
        Ok((system, tools))
    }

    /// What the conversation's agent folded its context into (`summary`, reaching the message
    /// `through`): kept, for the agent started next to go on from; as a tool writes, only while
    /// the consent holds. A wake of its own has no conversation: its folds end with it.
    pub(in crate::steward) fn keep_steward_summary(&self, summary: &str, through: Option<&str>) {
        let _acting = self.steward.acting.lock().unwrap();
        if !self.steward_settings().is_ok_and(|s| self.steward_ready(&s)) {
            return;
        }
        match self.db.keep_summary(summary, through, now_ms()) {
            Ok(true) => self.steward_changed(),
            Ok(false) => {}
            Err(e) => crate::base::config::log(format!("管家的对话摘要没有存下：{e:#}")),
        }
    }

    /// Delete a brief the person no longer wants; its activity row stays, so today's is not
    /// written again. Whether there was one.
    pub fn drop_steward_brief(&self, id: &str) -> Result<bool> {
        let dropped = self.db.drop_brief(id)?;
        if dropped {
            self.steward_changed();
        }
        Ok(dropped)
    }

    /// Clear the conversation: its messages are deleted and no later answer is given them as
    /// history. What the steward kept from it (the wiki, follow-ups) and the briefs stay. Not while it
    /// is answering, or the answer would come back to a cleared conversation.
    pub fn clear_steward_messages(&self) -> Result<Value> {
        {
            // Under `doing`'s lock, as an answer begins (`conversation_run`): it begins before and
            // this waits for it, or this comes first and it finds its message gone.
            let doing = self.steward.doing.lock().unwrap();
            if doing.front.is_some() {
                bail!("它正在回复，等回完再清空");
            }
            self.db.clear_conversation()?;
            crate::base::layout::remove(&self.cfg.layout.steward_images());
        }
        // Its agent ends with it: the next message begins anew.
        self.end_steward_conversation();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person writes to the steward in the app, maybe with pictures (`images`, as a run's
    /// message takes them: any refused refuses the message); its answer comes back once written.
    pub async fn steward_message(self: &Arc<Self>, ask: MessageAsk) -> Result<Value> {
        let images = crate::attachments::decode(&ask.images)?;
        let mut said = Self::steward_said(&ask.text, Via::App, images.len()).context("消息是空的")?;
        said.images = self.keep_steward_images(&said.id, images.into_iter().map(|(c, _)| c).collect())?;
        self.db.add_message(&said)?;
        self.steward_changed();
        let answer = self.steward_answer(&said, || true).await?.context("对话清空了，这句不再回答")?;
        Ok(json!({ "id": answer.reply.id }))
    }

    /// What the person said `via` the app or WeChat, as a message of the conversation to keep,
    /// its pictures (`images` of them) kept after; none when it has neither words nor pictures.
    pub(crate) fn steward_said(text: &str, via: Via, images: usize) -> Option<Message> {
        let text = text.trim();
        (!text.is_empty() || images > 0).then(|| Message {
            id: new_id("u"),
            kind: MessageKind::User,
            text: text.to_string(),
            at: now_ms(),
            via,
            images: vec![],
            looked: vec![],
            pages: vec![],
        })
    }

    /// Keep the checked pictures of message `id` in its folder, in order.
    pub(crate) fn keep_steward_images(&self, id: &str, images: Vec<Checked>) -> Result<Vec<Picture>> {
        if images.is_empty() {
            return Ok(vec![]);
        }
        let dir = self.cfg.layout.steward_images().join(id);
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
        let Some(m) = self.db.message(id)? else { return Ok(None) };
        let Some(p) = n.checked_sub(1).and_then(|i| m.images.get(i)) else { return Ok(None) };
        if p.file.contains(['/', '\\']) || p.file.starts_with('.') {
            return Ok(None);
        }
        let Ok(bytes) = std::fs::read(self.cfg.layout.steward_images().join(&m.id).join(&p.file)) else {
            return Ok(None);
        };
        Ok(crate::attachments::sniff(&bytes).map(|(mime, _)| (mime, bytes)))
    }

    /// The pictures of `m` as pi's image content, read back and checked again; one gone or
    /// changed is left out.
    pub(in crate::steward) fn steward_images_of(&self, m: &Message) -> Vec<Value> {
        let dir = self.cfg.layout.steward_images().join(&m.id);
        m.images
            .iter()
            .filter_map(|p| {
                let bytes = std::fs::read(dir.join(&p.file)).ok()?;
                let c = crate::attachments::check(bytes, 1).ok()?;
                Some(json!({ "type": "image", "mimeType": c.mime, "data": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &c.bytes) }))
            })
            .collect()
    }

    /// Try the model settings with one short answer, in a process of its own with no tools: the
    /// answer, and how long it took, to the tenth of a second, so the person sees how fast the
    /// model is. Neither lane waits for it, and what went wrong is only said here.
    pub async fn test_steward(self: &Arc<Self>) -> Result<Value> {
        let l = self.language();
        let settings = self.steward_set_up()?;
        let key = self.steward_key(&settings)?;
        let start = std::time::Instant::now();
        let app = self.clone();
        let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar()).await??;
        let line = json!({
            "type": "start",
            "api": settings.api,
            "baseUrl": settings.endpoint(),
            "model": settings.model,
            "key": key,
            "system": "",
            "prompt": prompts::test(l),
            "tools": [],
        });
        let text = self.run_sidecar(&dir, &line, &mut NoTools, None, &settings, l).await?;
        let secs = start.elapsed().as_secs_f64();
        Ok(json!({ "reply": text, "took": tr!(l, "用时 {secs:.1} 秒", "took {secs:.1} s") }))
    }

    /// Every minute: commit what the person wrote in the wiki elsewhere, remind of the follow-ups
    /// due, and queue what the background is to do (`back`), never waiting for it: settle the
    /// conflicts with the person's Git repository when some wait and nothing else is queued; fold
    /// back the copies named with their kind once after the service starts; today's brief once it
    /// is due (a look over what came in, then the ask); else, with nothing queued, revisit the wiki
    /// once a night (late, when the Mac slept through 03:00), or look over what came in once the
    /// person's interval has passed.
    pub async fn steward_tick(self: &Arc<Self>) -> Result<()> {
        use super::back::BackJob;
        // What the person wrote in their own editor becomes theirs once they leave it a while.
        crate::base::config::logged(self.sync_wiki(), "wiki not committed");
        let Ok(s) = self.steward_set_up() else { return Ok(()) };
        self.remind_due_follow_ups()?;
        let idle = self.back_idle();
        // Conflicts with the person's repository hold its sync back: settled before anything else.
        if idle && self.merge_due() {
            self.queue_back(BackJob::Merge);
            return Ok(());
        }
        // Copies an earlier version made are folded back once it starts, not left until night.
        if !self.steward.kind_copies_folded.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.queue_back(BackJob::FoldCopies);
        }
        if self.brief_due(&s)? {
            self.queue_back(BackJob::Brief);
            return Ok(());
        }
        if !idle {
            return Ok(());
        }
        if let Some(since) = self.revisit_due()? {
            self.queue_back(BackJob::Revisit { since });
            return Ok(());
        }
        let every = i64::from(s.organize_minutes) * 60 * 1000;
        let began = *self.steward.organized.lock().unwrap();
        match (self.organized_until()?, began) {
            // Before any look went well, the first comes at once and goes a month back: the
            // person sees who it thinks they are without waiting. Tried again each interval.
            (None, None) => self.queue_back(BackJob::Organize { folder: None }),
            // Since the service started (or the interval changed), a whole interval first.
            (Some(_), None) => *self.steward.organized.lock().unwrap() = Some(now_ms()),
            (_, Some(last)) if now_ms() - last >= every => self.queue_back(BackJob::Organize { folder: None }),
            _ => {}
        }
        Ok(())
    }

    /// Where the next look over what came in reads from: up to where the last one that went
    /// well read; none before the first.
    pub(crate) fn organized_until(&self) -> Result<Option<i64>> {
        Ok(self.db.latest_activity(ActivityKind::Organized)?.and_then(|e| match e.data {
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
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        if source.kind != SourceKind::Folder || source.tidy == crate::steward::TidyEvery::Off {
            bail!("先在这个文件夹上选每天或每周收拾");
        }
        self.organize_now(Some(source.id))
    }

    /// Organize what came in now, with folder source `folder`'s tidy plan when there is one. It
    /// is queued for the background, after the job under way, and the page follows it through the
    /// steward's events: a look can take longer than a request waits.
    fn organize_now(self: &Arc<Self>, folder: Option<String>) -> Result<Value> {
        self.steward_set_up()?;
        self.queue_back(super::back::BackJob::Organize { folder });
        Ok(json!({ "ok": true }))
    }

    /// Look over what came in since the last look that went well (a month back before the
    /// first), with folder `folder`, or else the first folder due.
    pub(in crate::steward) async fn organize_since_last(self: &Arc<Self>, folder: Option<String>) -> Result<()> {
        let until = self.organized_until()?;
        let since = until.unwrap_or_else(|| now_ms() - FIRST_LOOK_MS);
        self.steward_organize(since, until.is_none(), folder).await
    }

    /// When the wiki was last revisited; none in the last month.
    fn last_revisit(&self) -> Result<Option<i64>> {
        let since = now_ms() - FIRST_LOOK_MS;
        Ok(self
            .db
            .activity_between(since, i64::MAX)?
            .iter()
            .filter(|e| e.kind() == ActivityKind::Revisited)
            .map(|e| e.at)
            .max())
    }

    /// Whether tonight's revisit is due, and since when to look: once a night, from 03:00 (or
    /// once the Mac wakes after it), when the wiki changed between the last revisit (a day back
    /// before the first) and that night. Looked into once a night, whatever it finds.
    fn revisit_due(&self) -> Result<Option<i64>> {
        let (midnight, minute) = self.clock().today();
        self.revisit_due_for(revisit_slot(midnight, minute))
    }

    /// `revisit_due` for the revisit of `night` (that night's 03:00).
    pub(crate) fn revisit_due_for(&self, night: i64) -> Result<Option<i64>> {
        {
            let mut checked = self.steward.revisit_checked.lock().unwrap();
            if *checked == Some(night) {
                return Ok(None);
            }
            *checked = Some(night);
        }
        let store = self.wiki();
        let last = self.last_revisit()?;
        if !store.exists() || last.is_some_and(|t| t >= night) {
            return Ok(None);
        }
        let since = last.unwrap_or(night - DAY_MS);
        Ok((!store.log_between(since, night).is_empty()).then_some(since))
    }

    /// Revisit the wiki as it is, what changed since `since` first: fold back the copies named with
    /// their kind (`fold_kind_copies`), then wake the agent to merge what
    /// says the same, update or retract what went stale, link what is related and keep the open
    /// follow-ups true, with Janus's checks. Logged, and appended to `log.md` even when nothing
    /// needed changing.
    pub async fn steward_revisit(self: &Arc<Self>, since: i64) -> Result<()> {
        let l = self.language();
        let c = self.clock();
        let started = now_ms();
        let heading = tr!(l, "{} 回看", "{} revisit", c.format(started, "%Y-%m-%d %H:%M"));
        let era = self.back_era();
        let one = self.steward.busy.lock().await;
        let mut wake = Wake::new(Job::Revisit, None, None);
        self.fold_kind_copies(&mut wake, l);
        let prompt = prompts::revisit(
            l,
            &c.format(since, "%Y-%m-%d %H:%M"),
            &crate::steward::wiki::me_name(l),
            &self.wiki_lint(l),
        );
        let woke = self.wake_held(&one, &mut wake, prompt).await;
        // Written as a tool writes, under `acting`: nothing once the background was stopped.
        let _acting = self.steward.acting.lock().unwrap();
        if self.back_stopped(era) {
            return woke.map(drop);
        }
        let lines =
            self.append_wiki_lines(&wake, &heading, &woke, Some(tr!(l, "没有要改的", "Nothing needed changing")))?;
        drop(one);
        woke?;
        self.db.add_activity(&Activity::new(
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
        let lines = &wake.wiki_lines;
        let written = match (lines.is_empty(), &nothing, woke) {
            (false, _, _) => lines.clone(),
            (true, Some(n), Ok(_)) => vec![n.clone()],
            _ => vec![],
        };
        if !written.is_empty() {
            let _wiki = self.steward.wiki.lock().unwrap();
            self.wiki().append_log(heading, &written)?;
        }
        self.steward_changed();
        Ok(lines.len())
    }

    /// Look over what came in since `since` (the `first` look, a month back, marks no page new to
    /// the person), at most `LOOK_MAX` items, with folder source `folder` or else the first folder
    /// due to be tidied: collect, then, when there is anything, wake the agent to note what the
    /// person must follow up, keep the wiki up to date and propose a plan for the folder. Logged,
    /// and appended to the wiki's `log.md` with the pages it let be. A failure is tried again at
    /// the next interval, from the same place and with the same folder.
    pub async fn steward_organize(self: &Arc<Self>, since: i64, first: bool, folder: Option<String>) -> Result<()> {
        let started = now_ms();
        let era = self.back_era();
        *self.steward.organized.lock().unwrap() = Some(started);
        self.collect_steward(SourceKind::ALL).await?;
        let l = self.language();
        let c = self.clock();
        // New is what came in since (when collected), not what happened since: a file copied
        // with its old date, a notification read after the service was down, are new too.
        let look = self.db.items_to_look(since, LOOK_MAX)?;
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
                crate::base::config::log(format!("管家没能看文件夹 {id}：{e:#}"));
                self.tidy_unlisted(&id)?;
                None
            }
            None => None,
        };
        if look.items.is_empty() && folder.is_none() {
            // Nothing to look at is not a failure to look.
            self.note_failure(Job::Organize, None);
            return Ok(());
        }
        let prompt = prompts::organize(l, &c.format(since, "%Y-%m-%d %H:%M"), &crate::steward::wiki::me_name(l))
            + &tools::items_text(self, &look.items, look.more, l)?
            + folder.as_ref().map(|f| f.prompt.as_str()).unwrap_or_default();
        let heading = c.format(started, "%Y-%m-%d %H:%M");
        let one = self.steward.busy.lock().await;
        // A copy named with its kind would take what this look writes for the page it copies.
        self.fold_kind_copies(&mut Wake::new(Job::Revisit, None, None), l);
        let mut wake = Wake { first_look: first, ..Wake::new(Job::Organize, None, None) };
        let woke = self.wake_held(&one, &mut wake, prompt).await;
        // Written as a tool writes, under `acting`: nothing once the background was stopped, so
        // a look whose consent was withdrawn, or whose data was forgotten, leaves no `Organized`.
        let _acting = self.steward.acting.lock().unwrap();
        if self.back_stopped(era) {
            return woke.map(drop);
        }
        self.append_wiki_lines(&wake, &heading, &woke, None)?;
        drop(one);
        woke?;
        if let Some(f) = &folder {
            self.tidy_looked(f, &wake)?;
        }
        // Read up to where this look's items end: the next reads on from there. A look that
        // failed leaves it, and the next tries the same again.
        let count = look.items.len();
        self.db.add_activity(&Activity::new(
            ActivityData::Organized(OrganizedLog { since, until, count }),
            None,
            now_ms(),
        ))?;
        self.steward_changed();
        Ok(())
    }

    /// Collect the sources of `kinds`, while the steward is set up: notifications every minute,
    /// the others at their pace. Notifications' words past their 30 days are cleared first, set
    /// up or not.
    pub async fn steward_collect_tick(self: &Arc<Self>, kinds: &[SourceKind]) -> Result<()> {
        if kinds.contains(&SourceKind::Notifications) {
            self.expire_steward_notifications()?;
        }
        let s = self.steward_settings()?;
        if self.steward_ready(&s) {
            self.collect_steward(kinds).await?;
        }
        Ok(())
    }

    /// Undo logged action `id`: put a page of the wiki back as it was before, take a follow-up
    /// back, put back what the steward changed of one or open one it closed, stop a run dispatched
    /// to a team before it delivers, put back what a folder's plan changed. A chat it started is
    /// not undone: what its agent did is in the person's folder, and the chat is theirs to close.
    pub async fn undo_steward(self: &Arc<Self>, id: &str) -> Result<Value> {
        let e = self.db.activity_entry(id)?.context("没有这条记录")?;
        if let Some(why) = self.undo_blocked(&e, &self.undo_look()) {
            bail!(why);
        }
        let mut left = vec![];
        match &e.data {
            ActivityData::Wiki(w) => self.restore_wiki(&w.page, &w.commit)?,
            ActivityData::FollowUp(f) => self.take_back_follow_up(&f.follow_up)?,
            ActivityData::FollowUpChanged(c) => self.undo_follow_up(&c.follow_up, Some(&c.was))?,
            ActivityData::FollowUpClosed(c) => self.undo_follow_up(&c.follow_up, None)?,
            ActivityData::Dispatched(d) => {
                let row = self.db.record(&d.run)?.context("这个任务已经删了")?;
                self.stop_dispatched(DispatchTarget::Team, &row).await?;
            }
            ActivityData::Tidied(t) => left = self.undo_tidied(t)?,
            _ => bail!("这一步没有可以撤销的"),
        }
        self.db.set_activity_undone(id, now_ms())?;
        self.steward_changed();
        // What of a folder's plan could not be put back, in words; empty for the rest.
        Ok(json!({ "ok": true, "left": left }))
    }

    /// What undoing an activity row needs to know of the wiki, read once for a page of rows: each
    /// page's latest commit, and the pages changed and not committed.
    pub(in crate::steward) fn undo_look(&self) -> UndoLook {
        let store = self.wiki();
        UndoLook { latest: store.latest_commits(), pending: store.pending().into_iter().map(|(n, _)| n).collect() }
    }

    /// Why activity row `e` cannot be undone now; none when it can. The page offers undo only then,
    /// and `undo_steward` checks the same.
    pub(in crate::steward) fn undo_blocked(&self, e: &Activity, look: &UndoLook) -> Option<String> {
        if e.undone_at.is_some() {
            return Some("这一步已经撤销过了".into());
        }
        let why: Result<Option<String>> = (|| {
            Ok(match &e.data {
                ActivityData::Wiki(w) => self.wiki_restore_blocked(&w.page, &w.commit, &look.latest, &look.pending),
                ActivityData::FollowUp(f) => self.take_back_blocked(&f.follow_up)?,
                ActivityData::FollowUpChanged(c) => self.follow_up_undo_blocked(&c.follow_up, &e.data)?,
                ActivityData::FollowUpClosed(c) => self.follow_up_undo_blocked(&c.follow_up, &e.data)?,
                ActivityData::Dispatched(d) => match (&d.to, self.db.record(&d.run)?) {
                    (PassedTo::Chat { .. }, _) => Some("对话不能撤销：要停下这一轮就在对话里停".into()),
                    (PassedTo::Team { .. }, None) => Some("这个任务已经删了".into()),
                    (PassedTo::Team { .. }, Some(row)) => self.stop_blocked(DispatchTarget::Team, &row),
                },
                ActivityData::Tidied(t) => self.tidied_undo_blocked(t)?,
                ActivityData::Suggested(_)
                | ActivityData::Organized(_)
                | ActivityData::Brief(_)
                | ActivityData::Revisited(_)
                | ActivityData::Collected(_)
                | ActivityData::Drafted(_)
                | ActivityData::Relayed(_)
                | ActivityData::Answered(_)
                | ActivityData::Stopped(_)
                | ActivityData::TidyLooked(_)
                | ActivityData::Used(_)
                | ActivityData::Ran(_) => Some("这一步没有可以撤销的".into()),
            })
        })();
        why.unwrap_or_else(|e| Some(format!("{e:#}")))
    }
}

/// A run with no tools: a test of the model settings.
struct NoTools;

impl crate::steward::sidecar::Talk for NoTools {
    async fn tool(&mut self, name: &str, _args: &Value) -> (String, bool) {
        (format!("no tool {name}"), true)
    }
}
