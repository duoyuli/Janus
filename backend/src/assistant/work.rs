//! When the assistant wakes and what the person does with what it did. A wake is one short session
//! of the agent: the daily brief at the person's time, looking over what came in at the person's
//! interval, an answer to their message, or a test of the model settings; one at a time.
//! Notifications are collected every minute (macOS keeps them only a while), the other sources
//! every quarter hour, and all of them before a brief or a look.
//!
//! The person's actions: approve some changes of a proposal (they are made and logged), set one
//! aside, undo a logged action (a memory change restored, a todo taken back, folder changes moved
//! back), change or drop a memory entry, tick off or drop a todo.
// @project-doc docs/domains/20261202-assistant.md#wakes

use super::{Source, SourceKind, changes, prompts, tools};
use crate::attachments::Checked;
use crate::db::{FolderOp, LogEntry, LogKind, MemoryEntry, Message, MessageKind, Picture, ProposalStatus, Via};
use crate::lang::tr;
use crate::orchestrator::App;
use crate::util::{new_id, now_ms};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// How often folders and session records are collected while the assistant is set up.
pub const COLLECT_EVERY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// The assistant's minute: how often it looks whether its brief is due, judges what came in and
/// reads the notifications (macOS drops them soon, and reading them stays on this Mac).
pub const TICK: std::time::Duration = std::time::Duration::from_secs(60);
/// The sources each collection reads.
pub const NOTICE_SOURCES: &[SourceKind] = &[SourceKind::Notifications];
pub const OTHER_SOURCES: &[SourceKind] = &[SourceKind::Folder, SourceKind::Sessions];
/// How much of today's conversation a wake gets as history.
const HISTORY_MAX: usize = 40;

/// What the agent is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// The daily brief: what the person has to do and what is still unsettled; it notes todos.
    Brief,
    /// Looking over what came in for who the person is (memory) and folders to tidy; no brief.
    Organize,
    Reply,
    Test,
    /// Deciding on a batch of what came in (`judge`): no tools but its own.
    Judge,
}

impl Job {
    /// Whether this wake may use a tool for `p`. The brief and organizing have different ends:
    /// the brief finds what the person has to do (todos), organizing finds who they are (memory)
    /// and folders to tidy. An answer to the person may do whatever they ask, and only it reaches
    /// the teams; a test nothing.
    // @project-doc docs/domains/20261202-assistant.md#teams
    pub fn may_use(self, p: tools::Purpose) -> bool {
        use tools::Purpose::*;
        match self {
            Job::Brief => matches!(p, Read | Todo),
            Job::Organize => matches!(p, Read | Memory | Folder),
            Job::Reply => true,
            Job::Test | Job::Judge => false,
        }
    }
}

/// The minute of the day `HH:MM` names.
pub fn brief_minute(at: &str) -> Option<i64> {
    let (h, m) = at.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// While a wake runs: once it ends, however it ends, the assistant is doing nothing.
struct Awake<'a>(&'a App);

impl Drop for Awake<'_> {
    fn drop(&mut self) {
        *self.0.assistant.doing.lock().unwrap() = None;
        *self.0.assistant.wake.lock().unwrap() = None;
        *self.0.assistant.answering.lock().unwrap() = None;
        self.0.assistant_changed();
    }
}

/// A wake's tool calls, answered by the assistant's tools.
struct WakeTalk<'a> {
    app: &'a Arc<App>,
    job: Job,
    lookups: usize,
    l: crate::lang::Lang,
}

impl super::sidecar::Talk for WakeTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        self.app.assistant_tool(self.job, &mut self.lookups, name, args, self.l).await
    }
}

impl App {
    /// Run one wake of the agent for `job`, which writes message `by` (none for a test); its last
    /// words come back. One at a time: a second waits for the first.
    async fn wake(self: &Arc<Self>, job: Job, by: Option<&str>, prompt: String, history: Vec<Value>) -> Result<String> {
        let one = self.assistant.busy.lock().await;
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
        let settings = self.assistant_settings()?;
        if !self.assistant_ready(&settings) {
            bail!("助理还没有设置好：先选模型、填密钥，并同意读取信息");
        }
        let key = self.assistant_key(&settings)?;
        {
            let mut doing = self.assistant.doing.lock().unwrap();
            if !begin()? {
                return Ok(None);
            }
            *doing = Some(job);
        }
        *self.assistant.wake.lock().unwrap() = by.map(str::to_string);
        // Each wake starts having read nothing from outside (`teams`).
        *self.assistant.answering.lock().unwrap() = said.cloned();
        self.assistant.outside.store(false, std::sync::atomic::Ordering::SeqCst);
        self.assistant_changed();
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
            Ok(_) => self.assistant.failure.lock().unwrap().remove(&job),
            Err(e) => self.assistant.failure.lock().unwrap().insert(job, format!("{e:#}")),
        };
        result.map(Some)
    }

    /// Write the brief now: collect, then wake the agent with what came in since the last brief.
    pub async fn assistant_brief(self: &Arc<Self>) -> Result<Value> {
        self.collect_assistant(SourceKind::ALL).await?;
        let l = self.language();
        let since = self.db.latest_brief()?.map(|b| b.at).unwrap_or_else(|| now_ms() - 24 * 3600 * 1000);
        let since = self.clock().format(since, "%Y-%m-%d %H:%M");
        let id = new_id("b");
        let text = self.wake(Job::Brief, Some(&id), prompts::brief(l, &since), vec![]).await?;
        let m = Message { id, kind: MessageKind::Brief, text, at: now_ms(), via: Via::App, images: vec![] };
        self.db.add_message(&m)?;
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Brief,
            data: json!({ "brief": m.id }),
            at: m.at,
            undone_at: None,
        })?;
        self.weixin_brief_written(&m.id)?;
        self.assistant_changed();
        Ok(json!({ "id": m.id }))
    }

    /// Delete a brief the person no longer wants; its row in the log stays, so today's is not
    /// written again. Whether there was one.
    pub fn drop_assistant_brief(&self, id: &str) -> Result<bool> {
        let dropped = self.db.drop_brief(id)?;
        if dropped {
            self.assistant_changed();
        }
        Ok(dropped)
    }

    /// Clear the conversation: its messages are deleted and no later answer is given them as
    /// history. What the assistant kept from it (memory, todos) and the briefs stay. Not while it
    /// is answering, or the answer would come back to a cleared conversation.
    pub fn clear_assistant_messages(&self) -> Result<Value> {
        {
            // Under `doing`'s lock, as an answer begins (`wake_held`): it begins before and this
            // waits for it, or this comes first and it finds its message gone.
            let doing = self.assistant.doing.lock().unwrap();
            if *doing == Some(Job::Reply) {
                bail!("它正在回复，等回完再清空");
            }
            self.db.clear_conversation()?;
            crate::layout::remove(&self.cfg.layout.assistant_images());
        }
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person writes to the assistant in the app, maybe with pictures (`images`, as a run's
    /// message takes them: any refused refuses the message); its answer comes back once written.
    pub async fn assistant_message(self: &Arc<Self>, body: &Value) -> Result<Value> {
        let text = body["text"].as_str().unwrap_or_default();
        let images = crate::attachments::decode(body["images"].as_array().map_or(&[][..], |a| a.as_slice()))?;
        let mut said = Self::assistant_said(text, Via::App, images.len()).context("消息是空的")?;
        said.images = self.keep_assistant_images(&said.id, images.into_iter().map(|(c, _)| c).collect())?;
        self.db.add_message(&said)?;
        self.assistant_changed();
        let reply = self.assistant_answer(&said, || true).await?.context("对话清空了，这句不再回答")?;
        Ok(json!({ "id": reply.id }))
    }

    /// What the person said `via` the app or WeChat, as a message of the conversation to keep,
    /// its pictures (`images` of them) kept after; none when it has neither words nor pictures.
    pub(crate) fn assistant_said(text: &str, via: Via, images: usize) -> Option<Message> {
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
    pub(crate) fn keep_assistant_images(&self, id: &str, images: Vec<Checked>) -> Result<Vec<Picture>> {
        if images.is_empty() {
            return Ok(vec![]);
        }
        let dir = self.cfg.layout.assistant_images().join(id);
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
    pub fn assistant_image(&self, id: &str, n: usize) -> Result<Option<(&'static str, Vec<u8>)>> {
        let Some(m) = self.db.message(id)? else { return Ok(None) };
        let Some(p) = n.checked_sub(1).and_then(|i| m.images.get(i)) else { return Ok(None) };
        if p.file.contains(['/', '\\']) || p.file.starts_with('.') {
            return Ok(None);
        }
        let Ok(bytes) = std::fs::read(self.cfg.layout.assistant_images().join(&m.id).join(&p.file)) else {
            return Ok(None);
        };
        Ok(crate::attachments::sniff(&bytes).map(|(mime, _)| (mime, bytes)))
    }

    /// The pictures of `m` as pi's image content, read back and checked again; one gone or
    /// changed is left out.
    pub(super) fn assistant_images_of(&self, m: &Message) -> Vec<Value> {
        let dir = self.cfg.layout.assistant_images().join(&m.id);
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
    pub(crate) async fn assistant_answer(
        self: &Arc<Self>,
        said: &Message,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        // The person goes first: a judgment under way stops, none starts until they are answered.
        let _first = self.assistant_foreground()?;
        let one = self.assistant.busy.lock().await;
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
        prompt.push_str(&self.teams_prompt_tail(&self.assistant_settings()?, l)?);
        let images = self.assistant_images_of(said);
        // Checked again as the wake begins: the conversation may be cleared just before.
        let begin = || Ok(self.db.has_message(&said.id)? && still());
        let wake = self.wake_held(&one, Job::Reply, Some(&id), Some(said), prompt, history, images, begin);
        let Some(reply) = wake.await? else {
            return Ok(None);
        };
        let m = Message { id, kind: MessageKind::Reply, text: reply, at: now_ms(), via: said.via, images: vec![] };
        let kept = self.db.add_reply(&said.id, &m)?;
        self.assistant_changed();
        Ok(kept.then_some(m))
    }

    /// Try the model settings with one short answer: the answer, and how long it took, to the
    /// tenth of a second, so the person sees how fast the model is.
    pub async fn test_assistant(self: &Arc<Self>) -> Result<Value> {
        let l = self.language();
        let start = std::time::Instant::now();
        let text = self.wake(Job::Test, None, prompts::test(l), vec![]).await?;
        let secs = start.elapsed().as_secs_f64();
        Ok(json!({ "reply": text, "took": tr!(l, "用时 {secs:.1} 秒", "took {secs:.1} s") }))
    }

    /// Every minute: write the daily brief once its time has come and today has none yet; else
    /// look over what came in once the person's interval has passed.
    pub async fn assistant_tick(self: &Arc<Self>) -> Result<()> {
        let s = self.assistant_settings()?;
        if !self.assistant_ready(&s) || self.assistant.doing.lock().unwrap().is_some() {
            return Ok(());
        }
        if let Some(at) = brief_minute(&s.brief_at) {
            let (midnight, minute) = self.clock().today();
            // Written today, even if the person deleted it since.
            let done_today = self.db.log_between(midnight, i64::MAX)?.iter().any(|e| e.kind == LogKind::Brief);
            // A failed brief is not retried every minute: the next try is tomorrow, or by hand.
            let failed = self.assistant.failure.lock().unwrap().contains_key(&Job::Brief);
            if minute >= at && !done_today && !failed {
                self.assistant_brief().await?;
                return Ok(());
            }
        }
        let every = i64::from(s.organize_minutes) * 60 * 1000;
        let last = *self.assistant.organized.lock().unwrap().get_or_insert_with(now_ms);
        if now_ms() - last >= every {
            self.assistant_organize(last).await?;
        }
        Ok(())
    }

    /// Look over what came in since `since`: collect, and when anything is new, wake the agent to
    /// keep its memory and todos up to date (and propose folder changes it may). No brief is
    /// written; what it kept is logged as always. A failure is not retried before the next
    /// interval.
    pub async fn assistant_organize(self: &Arc<Self>, since: i64) -> Result<()> {
        *self.assistant.organized.lock().unwrap() = Some(now_ms());
        self.collect_assistant(SourceKind::ALL).await?;
        if self.db.find_items(&[], Some(since), 1)?.is_empty() {
            return Ok(());
        }
        let l = self.language();
        let since = self.clock().format(since, "%Y-%m-%d %H:%M");
        self.wake(Job::Organize, None, prompts::organize(l, &since), vec![]).await?;
        Ok(())
    }

    /// Collect the sources of `kinds`, while the assistant is set up: notifications every minute,
    /// the others every quarter hour. Notifications' words past their 30 days are cleared first,
    /// set up or not.
    pub async fn assistant_collect_tick(self: &Arc<Self>, kinds: &[SourceKind]) -> Result<()> {
        if kinds.contains(&SourceKind::Notifications) {
            self.expire_assistant_notices()?;
        }
        let s = self.assistant_settings()?;
        if self.assistant_ready(&s) {
            self.collect_assistant(kinds).await?;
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
                data: json!({ "proposal": p.id, "title": p.title, "source": source.id, "done": done }),
                at: now_ms(),
                undone_at: None,
            })?;
        }
        self.assistant_changed();
        match error {
            Some(e) if done.is_empty() => Err(e),
            Some(e) => Ok(json!({ "done": done.len(), "error": format!("{e:#}") })),
            None => Ok(json!({ "done": done.len() })),
        }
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
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }

    /// Undo logged action `id`: restore a memory entry as it was, take a todo back, move folder
    /// changes back, stop a run passed on to a team before it delivers. What could not be undone
    /// is named in `left`.
    pub async fn undo_assistant(self: &Arc<Self>, id: &str) -> Result<Value> {
        let e = self.db.log_entry(id)?.context("没有这条记录")?;
        if e.undone_at.is_some() {
            bail!("这一步已经撤销过了");
        }
        let left = match e.kind {
            LogKind::Memory => {
                let now_id = e.data["after"]["id"].as_str().or(e.data["before"]["id"].as_str()).unwrap_or_default();
                match e.data["before"].as_object() {
                    Some(b) => {
                        let b = Value::Object(b.clone());
                        self.db.put_assistant_memory(&MemoryEntry {
                            id: b["id"].as_str().unwrap_or_default().to_string(),
                            topic: b["topic"].as_str().unwrap_or_default().to_string(),
                            text: b["text"].as_str().unwrap_or_default().to_string(),
                            basis: serde_json::from_value(b["basis"].clone()).unwrap_or_default(),
                            created_at: b["createdAt"].as_i64().unwrap_or_else(now_ms),
                            updated_at: now_ms(),
                        })?;
                    }
                    None => self.db.drop_assistant_memory(now_id)?,
                }
                vec![]
            }
            LogKind::Todo => {
                self.db.drop_todo(e.data["todo"].as_str().unwrap_or_default())?;
                vec![]
            }
            LogKind::Applied => {
                let source = self
                    .db
                    .get::<Source>(e.data["source"].as_str().unwrap_or_default())?
                    .context("这个文件夹信息源已经删了，没法撤销")?;
                let done: Vec<FolderOp> = serde_json::from_value(e.data["done"].clone())?;
                changes::undo(Path::new(&source.path), &done)
            }
            LogKind::Delegated => {
                let run = e.data["run"].as_str().unwrap_or_default();
                let row = self.db.run(run)?.context("这个任务已经删了")?;
                self.stop_passed_on(&row).await?;
                vec![]
            }
            LogKind::Proposed
            | LogKind::Collected
            | LogKind::Brief
            | LogKind::Judged
            | LogKind::Digest
            | LogKind::Drafted
            | LogKind::Relayed
            | LogKind::Answered
            | LogKind::Stopped => {
                bail!("这一步没有可以撤销的")
            }
        };
        self.db.set_log_undone(id, now_ms())?;
        self.assistant_changed();
        Ok(json!({ "left": left }))
    }

    /// The person rewrites a memory entry (`text`, `topic`) or drops it (`DELETE`); logged like the
    /// assistant's own changes, so it can be restored too.
    pub fn edit_assistant_memory(&self, id: &str, body: Option<&Value>) -> Result<Value> {
        let before = self.db.assistant_memory_entry(id)?.context("没有这条记忆")?;
        let after = match body {
            None => {
                self.db.drop_assistant_memory(id)?;
                None
            }
            Some(b) => {
                let mut m = before.clone();
                if let Some(t) = b["text"].as_str() {
                    m.text = t.trim().to_string();
                }
                if let Some(t) = b["topic"].as_str() {
                    m.topic = t.trim().to_string();
                }
                if m.text.is_empty() {
                    bail!("内容是空的");
                }
                m.updated_at = now_ms();
                self.db.put_assistant_memory(&m)?;
                Some(m)
            }
        };
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Memory,
            data: json!({ "before": tools::memory_json(&before), "after": after.as_ref().map(tools::memory_json), "byPerson": true }),
            at: now_ms(),
            undone_at: None,
        })?;
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person writes an entry of their own (`topic`, `text`); logged like the others, so it
    /// can be taken back.
    pub fn add_assistant_memory(&self, body: &Value) -> Result<Value> {
        let text = body["text"].as_str().map(str::trim).unwrap_or_default().to_string();
        if text.is_empty() {
            bail!("内容是空的");
        }
        let topic = body["topic"].as_str().map(str::trim).filter(|t| !t.is_empty()).unwrap_or("其他").to_string();
        let now = now_ms();
        let m = MemoryEntry { id: new_id("m"), topic, text, basis: vec![], created_at: now, updated_at: now };
        self.db.put_assistant_memory(&m)?;
        self.db.add_log(&LogEntry {
            id: new_id("l"),
            kind: LogKind::Memory,
            data: json!({ "before": null, "after": tools::memory_json(&m), "byPerson": true }),
            at: now,
            undone_at: None,
        })?;
        self.assistant_changed();
        Ok(json!({ "id": m.id }))
    }

    /// Tick off a todo (`done: true`) or bring it back; with no body, drop it.
    pub fn edit_assistant_todo(&self, id: &str, body: Option<&Value>) -> Result<Value> {
        let mut t = self.db.todo(id)?.context("没有这条待办")?;
        match body {
            None => self.db.drop_todo(id)?,
            Some(b) => {
                t.done_at = b["done"].as_bool().unwrap_or(true).then(now_ms);
                self.db.put_todo(&t)?;
            }
        }
        self.assistant_changed();
        Ok(json!({ "ok": true }))
    }
}
