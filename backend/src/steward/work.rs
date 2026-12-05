//! When the steward wakes and what the person does with what it did. A wake is one short session
//! of the agent: the daily brief at the person's time, looking over what came in at the person's
//! interval, an answer to their message, or a test of the model settings; one at a time.
//! Notifications are collected every minute (macOS keeps them only a while), the other sources
//! every quarter hour, and all of them before a brief or a look.
//!
//! The person's actions: approve some changes of a proposal (they are made and logged), set one
//! aside, undo a logged action (a page of the wiki put back, a follow-up taken back, folder
//! changes moved back, a run passed on stopped).
// @project-doc docs/domains/20261202-steward.md#wakes

use super::{Source, SourceKind, changes, prompts, tools};
use crate::attachments::Checked;
use crate::db::{FolderOp, LogEntry, LogKind, Message, MessageKind, Picture, ProposalStatus, Via};
use crate::lang::tr;
use crate::orchestrator::App;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// How often folders and session records are collected while the steward is set up.
pub const COLLECT_EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// The steward's minute: how often it looks whether its brief is due, judges what came in and
/// reads the notifications (macOS drops them soon, and reading them stays on this Mac).
pub const TICK: std::time::Duration = std::time::Duration::from_secs(60);
/// The sources each collection reads.
pub const NOTICE_SOURCES: &[SourceKind] = &[SourceKind::Notifications];
pub const OTHER_SOURCES: &[SourceKind] = &[SourceKind::Folder, SourceKind::Sessions];
/// How much of today's conversation a wake gets as history.
const HISTORY_MAX: usize = 40;
/// How far back the first look over what came in goes, before the wiki has been made.
const FIRST_LOOK_MS: i64 = 30 * DAY_MS;
const DAY_MS: i64 = 24 * 3600 * 1000;

/// What undoing log rows needs to know of the wiki (`App::undo_look`).
pub(super) struct UndoLook {
    latest: std::collections::HashMap<String, String>,
    pending: Vec<String>,
}

/// What the agent is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// The daily brief: what the person has to do and what is still unsettled; it notes
    /// follow-ups.
    Brief,
    /// Looking over what came in for who the person is (the wiki) and folders to tidy; no brief.
    Organize,
    /// The nightly inspection of the wiki as it is: duplicates, stale items, missing links; no
    /// new items.
    Inspect,
    Reply,
    Test,
    /// Deciding on a batch of what came in (`judge`): no tools but its own.
    Judge,
}

impl Job {
    /// Whether this wake may use a tool for `p`. The brief and organizing have different ends:
    /// the brief finds what the person has to do (follow-ups), organizing finds who they are (the
    /// wiki) and folders to tidy. An answer to the person may do whatever they ask, and only it reaches
    /// the teams; a test nothing.
    // @project-doc docs/domains/20261202-steward.md#teams
    pub fn may_use(self, p: tools::Purpose) -> bool {
        use tools::Purpose::*;
        match self {
            Job::Brief => matches!(p, Read | FollowUp),
            Job::Organize => matches!(p, Read | Wiki | Folder),
            Job::Inspect => matches!(p, Read | Wiki),
            Job::Reply => true,
            Job::Test | Job::Judge => false,
        }
    }
}

/// The minute of the day the nightly inspection is due: 03:00, Janus's time.
pub const INSPECT_MINUTE: i64 = 3 * 60;

/// The night whose inspection is due by now: today's 03:00 once it has come, else yesterday's
/// (`midnight` and `minute` of today).
pub fn inspect_slot(midnight: i64, minute: i64) -> i64 {
    let at = midnight + INSPECT_MINUTE * 60 * 1000;
    if minute >= INSPECT_MINUTE { at } else { at - DAY_MS }
}

/// The minute of the day `HH:MM` names.
pub fn brief_minute(at: &str) -> Option<i64> {
    let (h, m) = at.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// While a wake runs: once it ends, however it ends, the steward is doing nothing.
struct Awake<'a>(&'a App);

impl Drop for Awake<'_> {
    fn drop(&mut self) {
        *self.0.steward.doing.lock().unwrap() = None;
        *self.0.steward.wake.lock().unwrap() = None;
        *self.0.steward.answering.lock().unwrap() = None;
        self.0.steward_changed();
    }
}

/// A wake's tool calls, answered by the steward's tools.
struct WakeTalk<'a> {
    app: &'a Arc<App>,
    job: Job,
    lookups: usize,
    l: crate::lang::Lang,
}

impl super::sidecar::Talk for WakeTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        self.app.steward_tool(self.job, &mut self.lookups, name, args, self.l).await
    }
}

impl App {
    /// Run one wake of the agent for `job`, which writes message `by` (none for a test); its last
    /// words come back. One at a time: a second waits for the first.
    async fn wake(self: &Arc<Self>, job: Job, by: Option<&str>, prompt: String, history: Vec<Value>) -> Result<String> {
        let one = self.steward.busy.lock().await;
        // Nothing to check before it begins: it always does.
        Ok(self.wake_held(&one, job, by, None, prompt, history, vec![], || Ok(true)).await?.unwrap_or_default())
    }

    /// `wake`, with its lock (`busy`) already held, the person's message it answers (`said`, an
    /// answer's) and the pictures to show with the prompt (`images`, pi's image content); none,
    /// and no wake, when `begin` says no as it begins. `begin` is asked under `doing`'s lock, the
    /// one clearing the conversation checks, so a clear comes whole before it or after the wake
    /// is marked begun.
    #[allow(clippy::too_many_arguments)] // the wake's lock and its prompt's parts, each its own
    async fn wake_held(
        self: &Arc<Self>,
        _one: &tokio::sync::MutexGuard<'_, ()>,
        job: Job,
        by: Option<&str>,
        said: Option<&Message>,
        prompt: String,
        history: Vec<Value>,
        images: Vec<Value>,
        begin: impl FnOnce() -> Result<bool>,
    ) -> Result<Option<String>> {
        // Read once the wake before it is done: the person may have withdrawn consent meanwhile.
        let settings = self.steward_settings()?;
        if !self.steward_ready(&settings) {
            bail!("管家还没有设置好：先选模型、填密钥，并同意读取信息");
        }
        let key = self.steward_key(&settings)?;
        {
            let mut doing = self.steward.doing.lock().unwrap();
            if !begin()? {
                return Ok(None);
            }
            *doing = Some(job);
        }
        *self.steward.wake.lock().unwrap() = by.map(str::to_string);
        // Each wake starts having read nothing from outside (`teams`).
        *self.steward.answering.lock().unwrap() = said.cloned();
        self.steward.outside.store(false, std::sync::atomic::Ordering::SeqCst);
        // Nor any item it could cite in the wiki.
        self.steward.read_items.lock().unwrap().clear();
        self.steward_changed();
        // Said done also when the wake is dropped half way (its WeChat answering stopped).
        let _done = Awake(self);
        let result = async {
            let app = self.clone();
            let dir = tokio::task::spawn_blocking(move || app.ensure_sidecar()).await??;
            let l = self.language();
            let c = self.clock();
            let sources = self.db.list::<Source>()?;
            let mut system = prompts::system(l, settings.name(), &sources, &c.format(c.now, "%Y-%m-%d %H:%M %Z"));
            let teams = if job.may_use(tools::Purpose::Team) { self.teams_prompt(&settings, l)? } else { None };
            if let Some(teams) = &teams {
                system.push_str("\n\n");
                system.push_str(teams);
            }
            let start = json!({
                "type": "start",
                "api": settings.api,
                "baseUrl": settings.endpoint(),
                "model": settings.model,
                "key": key,
                "system": system,
                "history": history,
                "prompt": prompt,
                "images": images,
                "tools": tools::definitions(l, job, teams.is_some()),
                // Only against a model that never stops: lookups are counted by the tools.
                "maxTurns": 40,
            });
            let mut talk = WakeTalk { app: self, job, lookups: 0, l };
            self.run_sidecar(&dir, &start, &mut talk, None).await
        }
        .await;
        match &result {
            Ok(_) => self.steward.failure.lock().unwrap().remove(&job),
            Err(e) => {
                let failed = super::Failure { at: now_ms(), why: format!("{e:#}") };
                self.steward.failure.lock().unwrap().insert(job, failed)
            }
        };
        result.map(Some)
    }

    /// Write the brief now: collect, then wake the agent with what came in since the last brief.
    /// One at a time: a second, while one is written, is refused.
    pub async fn steward_brief(self: &Arc<Self>) -> Result<Value> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.steward.briefing.swap(true, SeqCst) {
            bail!("正在写简报，等这一份写完");
        }
        struct Writing<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for Writing<'_> {
            fn drop(&mut self) {
                self.0.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _writing = Writing(&self.steward.briefing);
        self.collect_steward(SourceKind::ALL).await?;
        let l = self.language();
        let since = self.db.latest_brief()?.map(|b| b.at).unwrap_or_else(|| now_ms() - 24 * 3600 * 1000);
        let from = since;
        let c = self.clock();
        let new = tools::new_items(self, since, l)?;
        let since = c.format(since, "%Y-%m-%d %H:%M");
        let journal = [c.now - 24 * 3600 * 1000, c.now].map(|t| c.format(t, "%Y-%m-%d")).join(l.pick("、", ", "));
        let id = new_id("b");
        let prompt =
            prompts::brief(l, &since, &journal) + &new + &self.open_follow_ups_text(l)? + &self.follow_up_teams(l)?;
        let text = self.wake(Job::Brief, Some(&id), prompt, vec![]).await?;
        let m = Message { id, kind: MessageKind::Brief, text, at: now_ms(), via: Via::App, images: vec![] };
        // What came in for it, kept with it: items go (notifications after 30 days), the count stays.
        let names: std::collections::HashMap<String, String> =
            self.db.list::<Source>()?.into_iter().map(|s| (s.id, s.name)).collect();
        let collected: Vec<Value> = self
            .db
            .items_seen_by_source(from, m.at + 1)?
            .into_iter()
            .map(|(source, count)| {
                let name = names.get(&source).cloned().unwrap_or_default();
                json!({ "source": source, "name": name, "count": count })
            })
            .collect();
        self.db.add_message(&m)?;
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Brief,
            data: json!({ "brief": m.id, "collected": collected }),
            at: m.at,
            undone_at: None,
        })?;
        self.weixin_brief_written(&m.id)?;
        self.steward_changed();
        Ok(json!({ "id": m.id }))
    }

    /// Delete a brief the person no longer wants; its row in the log stays, so today's is not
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
            // Under `doing`'s lock, as an answer begins (`wake_held`): it begins before and this
            // waits for it, or this comes first and it finds its message gone.
            let doing = self.steward.doing.lock().unwrap();
            if *doing == Some(Job::Reply) {
                bail!("它正在回复，等回完再清空");
            }
            self.db.clear_conversation()?;
            crate::layout::remove(&self.cfg.layout.steward_images());
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person writes to the steward in the app, maybe with pictures (`images`, as a run's
    /// message takes them: any refused refuses the message); its answer comes back once written.
    pub async fn steward_message(self: &Arc<Self>, body: &Value) -> Result<Value> {
        let text = body["text"].as_str().unwrap_or_default();
        let images = crate::attachments::decode(body["images"].as_array().map_or(&[][..], |a| a.as_slice()))?;
        let mut said = Self::steward_said(text, Via::App, images.len()).context("消息是空的")?;
        said.images = self.keep_steward_images(&said.id, images.into_iter().map(|(c, _)| c).collect())?;
        self.db.add_message(&said)?;
        self.steward_changed();
        let reply = self.steward_answer(&said, || true).await?.context("对话清空了，这句不再回答")?;
        Ok(json!({ "id": reply.id }))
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
    pub(super) fn steward_images_of(&self, m: &Message) -> Vec<Value> {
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

    /// Answer the person's message `said`, once kept: wake the agent with the conversation as
    /// history (today's, and back to `said` when it is older; what was answered before, not what
    /// waits after it) and keep its answer, said the same way. The one way any message is
    /// answered, from the app or WeChat. Decided once its turn to wake comes: none, and no wake,
    /// when the conversation was cleared meanwhile or the caller no longer wants it (`still`).
    pub(crate) async fn steward_answer(
        self: &Arc<Self>,
        said: &Message,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        // The person goes first: a judgment under way stops, none starts until they are answered.
        let _first = self.steward_foreground()?;
        let one = self.steward.busy.lock().await;
        // Words that send a draft or set it aside are Janus's to read, not the model's.
        if let Some(reply) = self.answer_draft_words(said, &still)? {
            return Ok(Some(reply));
        }
        let (midnight, _) = self.clock().today();
        let earlier = self.db.messages(midnight.min(said.at))?;
        let Some(at) = earlier.iter().position(|m| m.id == said.id) else { return Ok(None) };
        let history: Vec<Value> = earlier
            .iter()
            .enumerate()
            // A message the person wrote after this one waits for its own answer.
            .filter(|(i, m)| *i != at && !(m.kind == MessageKind::User && *i > at))
            .map(|(_, m)| m)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .take(HISTORY_MAX)
            .rev()
            .map(|m| {
                let role = if m.kind == MessageKind::User { "user" } else { "assistant" };
                json!({ "role": role, "text": prompts::with_pictures(self.language(), &m.text, m.images.len()) })
            })
            .collect();
        let id = new_id("a");
        let l = self.language();
        let mut prompt = prompts::reply(l, &said.text, said.via, said.images.len());
        prompt.push_str(&self.teams_prompt_tail(&self.steward_settings()?, l)?);
        let images = self.steward_images_of(said);
        // Checked again as the wake begins: the conversation may be cleared just before.
        let begin = || Ok(self.db.has_message(&said.id)? && still());
        let wake = self.wake_held(&one, Job::Reply, Some(&id), Some(said), prompt, history, images, begin);
        let Some(reply) = wake.await? else {
            return Ok(None);
        };
        let m = Message { id, kind: MessageKind::Reply, text: reply, at: now_ms(), via: said.via, images: vec![] };
        let kept = self.db.add_reply(&said.id, &m)?;
        self.steward_changed();
        Ok(kept.then_some(m))
    }

    /// Try the model settings with one short answer: the answer, and how long it took, to the
    /// tenth of a second, so the person sees how fast the model is.
    pub async fn test_steward(self: &Arc<Self>) -> Result<Value> {
        let l = self.language();
        let start = std::time::Instant::now();
        let text = self.wake(Job::Test, None, prompts::test(l), vec![]).await?;
        let secs = start.elapsed().as_secs_f64();
        Ok(json!({ "reply": text, "took": tr!(l, "用时 {secs:.1} 秒", "took {secs:.1} s") }))
    }

    /// Every minute: write the daily brief once its time has come and today has none yet; else
    /// inspect the wiki once a night (late, when the Mac slept through 03:00); else look over
    /// what came in once the person's interval has passed.
    pub async fn steward_tick(self: &Arc<Self>) -> Result<()> {
        // What the person wrote in their own editor becomes theirs once they leave it a while.
        crate::config::logged(self.sync_wiki(), "wiki not committed");
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) || self.steward.doing.lock().unwrap().is_some() {
            return Ok(());
        }
        if let Some(at) = brief_minute(&s.brief_at) {
            let (midnight, minute) = self.clock().today();
            // Written today, even if the person deleted it since.
            let done_today = self.db.latest_log(LogKind::Brief)?.is_some_and(|e| e.at >= midnight);
            // A brief that failed today is not tried again every minute: the next try is
            // tomorrow, or by hand.
            let failed = self.steward.failure.lock().unwrap().get(&Job::Brief).is_some_and(|f| f.at >= midnight);
            let writing = self.steward.briefing.load(std::sync::atomic::Ordering::SeqCst);
            if minute >= at && !done_today && !failed && !writing {
                self.steward_brief().await?;
                return Ok(());
            }
        }
        if let Some(since) = self.inspect_due()? {
            self.steward_inspect(since).await?;
            return Ok(());
        }
        let every = i64::from(s.organize_minutes) * 60 * 1000;
        let began = *self.steward.organized.lock().unwrap();
        match (self.organized_until()?, began) {
            // Before any look went well, the first comes at once and goes a month back: the
            // person sees who it thinks they are without waiting. Tried again each interval.
            (None, None) => self.steward_organize(now_ms() - FIRST_LOOK_MS, true).await?,
            // Since the service started (or the interval changed), a whole interval first.
            (Some(_), None) => *self.steward.organized.lock().unwrap() = Some(now_ms()),
            (since, Some(last)) if now_ms() - last >= every => match since {
                Some(since) => self.steward_organize(since, false).await?,
                None => self.steward_organize(now_ms() - FIRST_LOOK_MS, true).await?,
            },
            _ => {}
        }
        Ok(())
    }

    /// Where the next look over what came in reads from: where the last one that went well
    /// began; none before the first.
    pub(crate) fn organized_until(&self) -> Result<Option<i64>> {
        Ok(self.db.latest_log(LogKind::Organized)?.and_then(|e| e.data["until"].as_i64()))
    }

    /// The settings, when the steward may start a wake the person asked for now: set up, and
    /// at nothing else.
    fn free_now(&self) -> Result<super::Settings> {
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家还没有设置好：先选模型、填密钥，并同意读取信息");
        }
        if self.steward.doing.lock().unwrap().is_some() {
            bail!("管家正在忙，等这一件做完再来");
        }
        Ok(s)
    }

    /// The person asks it to look over what came in now, not at the next interval: since the
    /// last look (a month back before the wiki has been made). It goes on its own, and the page
    /// follows it through the steward's events: a look can take longer than a request waits.
    pub fn steward_organize_now(self: &Arc<Self>) -> Result<Value> {
        self.free_now()?;
        let until = self.organized_until()?;
        let first = until.is_none();
        let since = until.unwrap_or_else(|| now_ms() - FIRST_LOOK_MS);
        let app = self.clone();
        tokio::spawn(async move {
            crate::config::logged(app.steward_organize(since, first).await, "organize now");
        });
        Ok(json!({ "ok": true }))
    }

    /// The person asks it to inspect the wiki now, not tonight: what changed since the last
    /// inspection (a day back before the first). It goes on its own, like a look.
    pub fn steward_inspect_now(self: &Arc<Self>) -> Result<Value> {
        self.free_now()?;
        if !self.wiki().exists() {
            bail!("Wiki 还没有页，没有可以巡检的");
        }
        let since = self.last_inspection()?.unwrap_or_else(|| now_ms() - DAY_MS);
        let app = self.clone();
        tokio::spawn(async move {
            crate::config::logged(app.steward_inspect(since).await, "inspect now");
        });
        Ok(json!({ "ok": true }))
    }

    /// When the wiki was last inspected; none in the last month.
    fn last_inspection(&self) -> Result<Option<i64>> {
        let since = now_ms() - FIRST_LOOK_MS;
        Ok(self.db.log_between(since, i64::MAX)?.iter().filter(|e| e.kind == LogKind::Inspected).map(|e| e.at).max())
    }

    /// Whether tonight's inspection is due, and since when to look: once a night, from 03:00 (or
    /// once the Mac wakes after it), when the wiki changed between the last inspection (a day
    /// back before the first) and that night. Looked into once a night, whatever it finds.
    fn inspect_due(&self) -> Result<Option<i64>> {
        let (midnight, minute) = self.clock().today();
        self.inspect_due_for(inspect_slot(midnight, minute))
    }

    /// `inspect_due` for the inspection of `night` (that night's 03:00).
    pub(crate) fn inspect_due_for(&self, night: i64) -> Result<Option<i64>> {
        {
            let mut checked = self.steward.inspect_checked.lock().unwrap();
            if *checked == Some(night) {
                return Ok(None);
            }
            *checked = Some(night);
        }
        let store = self.wiki();
        let last = self.last_inspection()?;
        if !store.exists() || last.is_some_and(|t| t >= night) {
            return Ok(None);
        }
        let since = last.unwrap_or(night - DAY_MS);
        Ok((!store.log_between(since, night).is_empty()).then_some(since))
    }

    /// Inspect the wiki as it is, what changed since `since` first: wake the agent to merge
    /// what says the same, update or retract what went stale, and link what is related, with
    /// Janus's checks. Logged, and appended to `log.md` even when nothing needed changing.
    pub async fn steward_inspect(self: &Arc<Self>, since: i64) -> Result<()> {
        let l = self.language();
        let c = self.clock();
        let started = now_ms();
        let prompt =
            prompts::inspect(l, &c.format(since, "%Y-%m-%d %H:%M"), &super::wiki::me_name(l), &self.wiki_lint(l));
        let heading = tr!(l, "{} 巡检", "{} inspection", c.format(started, "%Y-%m-%d %H:%M"));
        let lines = self
            .wiki_wake(Job::Inspect, prompt, false, &heading, Some(tr!(l, "没有要改的", "Nothing needed changing")))
            .await?;
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Inspected,
            data: json!({ "changed": lines.len() }),
            at: now_ms(),
            undone_at: None,
        })?;
        self.steward_changed();
        Ok(())
    }

    /// Wake the agent for the wiki (`job`, the `first` look marking no page new) and append what
    /// it did to `log.md` under `heading`, or `nothing` when it changed nothing and that is
    /// worth a line: the lines it did.
    async fn wiki_wake(
        self: &Arc<Self>,
        job: Job,
        prompt: String,
        first: bool,
        heading: &str,
        nothing: Option<String>,
    ) -> Result<Vec<String>> {
        // Held through the wake and its log: what the wake did to the wiki is its own.
        let one = self.steward.busy.lock().await;
        self.steward.wiki_lines.lock().unwrap().clear();
        self.steward.first_look.store(first, std::sync::atomic::Ordering::SeqCst);
        let woke = self.wake_held(&one, job, None, None, prompt, vec![], vec![], || Ok(true)).await;
        self.steward.first_look.store(false, std::sync::atomic::Ordering::SeqCst);
        let lines = std::mem::take(&mut *self.steward.wiki_lines.lock().unwrap());
        let written = match (lines.is_empty(), &nothing, &woke) {
            (false, _, _) => lines.clone(),
            (true, Some(n), Ok(_)) => vec![n.clone()],
            _ => vec![],
        };
        if !written.is_empty() {
            let _wiki = self.steward.wiki.lock().unwrap();
            self.wiki().append_log(heading, &written)?;
        }
        drop(one);
        self.steward_changed();
        woke.map(|_| lines)
    }

    /// Look over what came in since `since` (the `first` look, a month back, marks no page new to
    /// the person): collect, and when anything is new, wake the agent to keep the wiki up to date
    /// (and propose folder changes it may). No brief is written; what it changed is logged as
    /// always, and appended to the wiki's `log.md` with the pages it let be. A failure is not
    /// retried before the next interval.
    pub async fn steward_organize(self: &Arc<Self>, since: i64, first: bool) -> Result<()> {
        let started = now_ms();
        *self.steward.organized.lock().unwrap() = Some(started);
        self.collect_steward(SourceKind::ALL).await?;
        // New is what came in since (when collected), not what happened since: a file copied
        // with its old date, a notification read after the service was down, are new too.
        let until = now_ms();
        let (_, count) = self.db.items_seen_since(since, 0)?;
        if count == 0 {
            *self.steward.looked.lock().unwrap() = Some(now_ms());
            // Nothing to look at is not a failure to look.
            self.steward.failure.lock().unwrap().remove(&Job::Organize);
            return Ok(());
        }
        let l = self.language();
        let c = self.clock();
        let prompt = prompts::organize(l, &c.format(since, "%Y-%m-%d %H:%M"), &super::wiki::me_name(l))
            + &tools::new_items(self, since, l)?
            + &self.open_proposals_text(l)?;
        let woke = self.wiki_wake(Job::Organize, prompt, first, &c.format(started, "%Y-%m-%d %H:%M"), None).await;
        *self.steward.looked.lock().unwrap() = Some(now_ms());
        woke?;
        // Read up to where this look began: the next reads on from there. A look that failed
        // leaves it, and the next tries the same again.
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Organized,
            data: json!({ "since": since, "until": until, "count": count }),
            at: now_ms(),
            undone_at: None,
        })?;
        Ok(())
    }

    /// Collect the sources of `kinds`, while the steward is set up: notifications every minute,
    /// the others every quarter hour. Notifications' words past their 30 days are cleared first,
    /// set up or not.
    pub async fn steward_collect_tick(self: &Arc<Self>, kinds: &[SourceKind]) -> Result<()> {
        if kinds.contains(&SourceKind::Notifications) {
            self.expire_steward_notices()?;
        }
        let s = self.steward_settings()?;
        if self.steward_ready(&s) {
            self.collect_steward(kinds).await?;
        }
        Ok(())
    }

    /// Approve the changes of proposal `id` at `changes` (their positions; all when none are
    /// named): they are made in order, and what was made is logged so it can be undone.
    pub fn approve_proposal(&self, id: &str, body: &Value) -> Result<Value> {
        let mut p = self.db.proposal(id)?.context("没有这个方案")?;
        if p.status != ProposalStatus::Open {
            bail!("这个方案已经处理过了");
        }
        let source = self.db.get::<Source>(&p.source)?.context("这个方案的文件夹信息源已经删了")?;
        let picked: Vec<FolderOp> = match body["changes"].as_array() {
            Some(at) => {
                let mut idx: Vec<usize> = at.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect();
                idx.sort_unstable();
                idx.dedup();
                idx.iter().map(|i| p.ops.get(*i).cloned().context("没有这一项改动")).collect::<Result<_>>()?
            }
            None => p.ops.clone(),
        };
        if picked.is_empty() {
            bail!("一项都没有选");
        }
        let (done, error) = changes::apply(Path::new(&source.path), &picked);
        if !done.is_empty() {
            p.status = ProposalStatus::Approved;
            p.decided_at = Some(now_ms());
            self.db.put_proposal(&p)?;
            self.db.add_log(&LogEntry {
                id: new_id("l"),
                kind: LogKind::Applied,
                data: json!({ "proposal": p.id, "title": p.title, "source": source.id, "path": source.path, "done": done }),
                at: now_ms(),
                undone_at: None,
            })?;
        }
        self.steward_changed();
        match error {
            Some(e) if done.is_empty() => Err(e),
            Some(e) => Ok(json!({ "done": done.len(), "error": format!("{e:#}") })),
            None => Ok(json!({ "done": done.len() })),
        }
    }

    /// The folder proposals still waiting for the person, for a look's prompt: what waits is not
    /// proposed again.
    pub(super) fn open_proposals_text(&self, l: crate::lang::Lang) -> Result<String> {
        let open: Vec<String> =
            self.db.open_proposals()?.iter().map(|p| format!("- {}（{}）", p.title, p.why)).collect();
        if open.is_empty() {
            return Ok(String::new());
        }
        Ok(tr!(
            l,
            "\n\n还在等用户审批的整理方案（不要再提一样的）：\n{}",
            "\n\nFolder proposals still waiting for the person (do not propose them again):\n{}",
            open.join("\n")
        ))
    }

    /// Set proposal `id` aside: nothing in the folder changes.
    pub fn dismiss_proposal(&self, id: &str) -> Result<Value> {
        let mut p = self.db.proposal(id)?.context("没有这个方案")?;
        if p.status != ProposalStatus::Open {
            bail!("这个方案已经处理过了");
        }
        p.status = ProposalStatus::Dismissed;
        p.decided_at = Some(now_ms());
        self.db.put_proposal(&p)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Undo logged action `id`: put a page of the wiki back as it was before, take a follow-up
    /// back, move folder changes back, stop a run passed on to a team before it delivers. What could not be undone
    /// is named in `left`.
    pub async fn undo_steward(self: &Arc<Self>, id: &str) -> Result<Value> {
        let e = self.db.log_entry(id)?.context("没有这条记录")?;
        if let Some(why) = self.undo_blocked(&e, &self.undo_look()) {
            bail!(why);
        }
        let left = match e.kind {
            LogKind::Wiki => {
                let page = e.data["page"].as_str().unwrap_or_default();
                self.restore_wiki(page, e.data["commit"].as_str().unwrap_or_default())?;
                vec![]
            }
            LogKind::FollowUp => {
                self.db.drop_follow_up(e.data["followUp"].as_str().unwrap_or_default())?;
                vec![]
            }
            LogKind::Applied => {
                let done: Vec<FolderOp> = serde_json::from_value(e.data["done"].clone())?;
                let left = changes::undo(Path::new(e.data["path"].as_str().unwrap_or_default()), &done);
                // Nothing moved back is not undone: the person sees why, and may try again.
                if !done.is_empty() && left.len() == done.len() {
                    bail!("一项都没能移回：{}", left.join("；"));
                }
                left
            }
            LogKind::Delegated => {
                let run = e.data["run"].as_str().unwrap_or_default();
                let row = self.db.run(run)?.context("这个任务已经删了")?;
                self.stop_passed_on(&row).await?;
                vec![]
            }
            _ => bail!("这一步没有可以撤销的"),
        };
        self.db.set_log_undone(id, now_ms())?;
        self.steward_changed();
        Ok(json!({ "left": left }))
    }

    /// What undoing a log row needs to know of the wiki, read once for a page of rows: each
    /// page's latest commit, and the pages changed and not committed.
    pub(super) fn undo_look(&self) -> UndoLook {
        let store = self.wiki();
        UndoLook { latest: store.latest_commits(), pending: store.pending().into_iter().map(|(n, _)| n).collect() }
    }

    /// Why log row `e` cannot be undone now; none when it can. The page offers undo only then,
    /// and `undo_steward` checks the same.
    pub(super) fn undo_blocked(&self, e: &LogEntry, look: &UndoLook) -> Option<String> {
        if e.undone_at.is_some() {
            return Some("这一步已经撤销过了".into());
        }
        let s = |k: &str| e.data[k].as_str().unwrap_or_default().to_string();
        let why: Result<Option<String>> = (|| {
            Ok(match e.kind {
                LogKind::Wiki => self.wiki_restore_blocked(&s("page"), &s("commit"), &look.latest, &look.pending),
                LogKind::FollowUp => match self.db.follow_up(&s("followUp"))? {
                    None => Some("这条跟进已经删了".into()),
                    Some(f) if self.follow_up_out(&f)? => Some("这条跟进已经派给团队了：先停止那个任务".into()),
                    Some(_) => None,
                },
                LogKind::Applied => match self.db.get::<Source>(&s("source"))? {
                    None => Some("这个文件夹信息源已经删了，没法撤销".into()),
                    Some(source) if source.path != s("path") => Some("这个文件夹信息源换了文件夹，没法撤销".into()),
                    Some(_) => None,
                },
                LogKind::Delegated => match self.db.run(&s("run"))? {
                    None => Some("这个任务已经删了".into()),
                    Some(row) => self.stop_blocked(&row),
                },
                LogKind::Proposed
                | LogKind::Suggested
                | LogKind::Organized
                | LogKind::Brief
                | LogKind::Inspected
                | LogKind::Judged
                | LogKind::Digest
                | LogKind::Drafted
                | LogKind::Relayed
                | LogKind::Answered
                | LogKind::Stopped => Some("这一步没有可以撤销的".into()),
            })
        })();
        why.unwrap_or_else(|e| Some(format!("{e:#}")))
    }
}
