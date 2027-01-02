//! The conversation's agent: one sidecar process that stays, its context going on from one
//! message to the next. Every message the person writes, in the app or in a chat channel, and Janus's
//! daily ask for the brief wait in one line and are given to it in turn: when it is at nothing,
//! as a new run (`prompt`); while it answers, put into that run (`steer`). Each answer it
//! finishes is kept as the answer to the newest message it had taken in; the messages before it
//! that had no answer of their own are answered with it. An answer to the ask for the brief is
//! the brief (`briefs`); one that answers the person too is also their reply. What came into the
//! conversation meanwhile (a run's note, a follow-up due) goes in before the next run. The process ends with the conversation (cleared, forgotten), when the consent is
//! withdrawn, or when what it was started with changes (the model settings, the key), once the run
//! under way has answered; the next message starts it anew from what Janus kept: the summary and the
//! messages after it.

use crate::Steward;
use crate::agent::model_error::{Fault, ModelFailure};
use crate::agent::prompts;
use crate::agent::stops::Stops;
use crate::agent::work::{Job, Task, Wake};
use crate::held::{Flag, Raised};
use crate::sidecar::{Ended, PATIENCE, Process, Talk};
use crate::store::StewardDb;
use crate::store::channels::ChannelKind;
use crate::store::projects::StewardProjectsDb;
use crate::store::{Message, MessageKind, Via};
use crate::{ModelAsked, ThinkingLevel};
use anyhow::{Result, anyhow};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, oneshot, watch};

/// How long after a message a bare yes still answers what was said to it.
const YES_WITHIN: i64 = crate::projects::DRAFT_LIFE;

/// What a message the person wrote got: the reply that answers it (its own, or the one to a later
/// message it was answered together with), whether this caller is the one to send it back where
/// the message came from (the newest of those answered together that came that way), and the
/// other messages that came that way whose answer goes with it.
#[derive(Debug)]
pub(crate) struct Answer {
    pub reply: Message,
    pub deliver: bool,
    pub with: Vec<String>,
}

/// The person's message, waiting in line for its answer.
pub(crate) struct Asked(oneshot::Receiver<Result<Option<Answer>>>);

impl Asked {
    /// Its answer, once there; none when the conversation was cleared before its turn or the
    /// caller no longer wanted it.
    pub(crate) async fn answer(self) -> Result<Option<Answer>> {
        self.0.await.unwrap_or_else(|_| Err(anyhow!("管家没有回答这一句")))
    }
}

/// A message waiting for the agent, and who waits for its answer: none once answered. What it
/// holds (the ask for the brief, `briefing`) is let go as it is answered, or once it leaves the
/// line and its run however that ends.
struct Asking {
    said: Message,
    still: Box<dyn Fn() -> bool + Send + Sync>,
    tx: Option<oneshot::Sender<Result<Option<Answer>>>>,
    held: Option<Raised>,
    /// How long it may wait for the model's provider: its run waits no longer than any it answers.
    patience: Duration,
}

impl Asking {
    /// Whether it is Janus's ask for the brief, not the person's message.
    fn is_brief(&self) -> bool {
        self.said.kind == MessageKind::Brief
    }

    fn settle(&mut self, a: Result<Option<Answer>>) {
        // Let go before the answer arrives: whoever hears it may ask again at once.
        drop(self.held.take());
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(a);
        }
    }
}

/// The conversation's agent and the messages waiting for it.
#[derive(Default)]
pub(crate) struct Talking {
    line: Mutex<VecDeque<Asking>>,
    /// Raised while a task gives the line to the agent: one at a time.
    driving: Flag,
    /// Told when a message joins the line: a run under way puts it in.
    came: Notify,
    /// The agent between its runs; taken out while one goes.
    session: Mutex<Option<Session>>,
    /// Each time the agent must end (`end_steward_conversation`): a run under way stops at once, and
    /// an agent started before is not used again.
    pub(crate) stops: Stops,
    /// The run's wait for the model's provider; over with the run (`awake`).
    pub(crate) waits: watch::Sender<Waits>,
}

/// Whether the run under way waits for the model's provider, and who was told.
#[derive(Default)]
pub(crate) struct Waits {
    /// What it waits to be over; none while it works.
    pub fault: Option<Fault>,
    /// The chat channels told of it in this run: each once.
    pub told: Vec<ChannelKind>,
}

impl Talking {
    /// Whether the agent is being given the messages in line.
    pub(crate) fn answering(&self) -> bool {
        self.driving.is_up()
    }

    /// Whether an agent waits between runs, its process running.
    #[cfg(test)]
    pub(super) fn agent_alive(&self) -> bool {
        self.session.lock().unwrap().as_mut().is_some_and(|s| s.process.alive())
    }
}

/// The agent's process and what it holds.
struct Session {
    process: Process,
    era: u64,
    /// Where it sends the conversation, and how it asks: what it was started with.
    model: ModelAsked,
    /// The levels the model takes, as it was started (`start`'s `levels`), once found.
    levels: Option<Vec<ThinkingLevel>>,
    /// The language its summaries are asked in.
    lang: Lang,
    /// The conversation's messages already in its context.
    known: HashSet<String>,
    /// The items it read: it may cite them in the wiki in any later run (`Wake::read`).
    read: HashSet<String>,
}

/// What a run of the conversation's agent answers with.
struct RunTalk<'a> {
    app: &'a Arc<Steward>,
    wake: Wake,
    l: Lang,
    /// The model asked, as the settings name it.
    model: String,
    /// The messages given to it this run, in order.
    given: Vec<Asking>,
    /// Messages put in, not yet taken in or turned away.
    sent: Vec<Asking>,
    /// Messages turned away (the run had ended): the next run's first.
    late: Vec<Asking>,
    /// The replies it kept.
    replies: Vec<String>,
}

impl Talk for RunTalk<'_> {
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool) {
        self.wake.unanswered = self.unanswered();
        let mut open = self.given.iter().rev().filter(|a| a.tx.is_some()).map(|a| &a.said);
        self.wake.in_chat = open.find(|m| m.via.channel().is_some()).cloned();
        self.app.steward_tool(&mut self.wake, name, args, self.l).await
    }

    fn stuck(&self) -> bool {
        self.wake.repeats.stuck()
    }

    fn compacted(&mut self, summary: &str, through: Option<&str>) {
        self.app.keep_steward_summary(summary, through);
    }

    async fn reply(&mut self, to: Option<&str>, text: &str) -> String {
        match self.keep_reply(to, text) {
            Ok(id) => id,
            Err(e) => {
                janus_base::config::log(format!("管家的回答没有存下：{e:#}"));
                String::new()
            }
        }
    }

    fn steered(&mut self, id: &str, ok: bool) {
        let Some(i) = self.sent.iter().position(|a| a.said.id == id) else { return };
        let a = self.sent.remove(i);
        if ok {
            if !a.is_brief() {
                // What it hands off carries the person's newest words, and what it
                // writes in the wiki from now on may be what they said.
                self.wake.said = Some(a.said.clone());
                self.wake.task = Task::Reply;
            }
            self.given.push(a);
        } else {
            self.late.push(a);
        }
    }

    fn waits(&mut self, failure: Option<&ModelFailure>) {
        // Any error the sidecar waits out is the provider's when nothing more is known of it.
        let fault = failure.map(|f| f.fault(&self.model).unwrap_or(Fault::Server(None)));
        let changed =
            self.app.state.talking.waits.send_if_modified(|w| std::mem::replace(&mut w.fault, fault) != fault);
        if changed {
            self.app.steward_changed();
        }
    }

    async fn next(&mut self) -> Value {
        loop {
            let came = self.app.state.talking.came.notified();
            let with: Vec<Via> = self.given.iter().chain(&self.sent).map(|a| a.said.via).collect();
            if let Some(mut a) = self.app.next_asking(Some(&with)) {
                // Gone (cleared) or no longer wanted: not put in. A clear waits for the run.
                if !self.app.still_asked(&a) {
                    a.settle(Ok(None));
                    continue;
                }
                let message = self.app.said_line(&a.said, self.l);
                let line =
                    json!({ "type": "steer", "message": message, "patience": crate::sidecar::patience(a.patience) });
                self.sent.push(a);
                return line;
            }
            came.await;
        }
    }
}

impl RunTalk<'_> {
    /// The messages still without an answer: those given and not answered yet (a message put in as
    /// an earlier one was answered stands before that answer), and those on their way or in line.
    fn unanswered(&self) -> HashSet<String> {
        let line = self.app.state.talking.line.lock().unwrap();
        let waiting = self.given.iter().filter(|a| a.tx.is_some()).chain(&self.sent).chain(&self.late).chain(&*line);
        waiting.map(|a| a.said.id.clone()).collect()
    }

    /// Keep `text` as the answer to message `to` (the newest given when it names none of them),
    /// answering every message given before it still without one: as the brief when the ask for
    /// it is among them, and as the reply to the person's when theirs are. The id the reply (or
    /// else the brief) is kept under.
    fn keep_reply(&mut self, to: Option<&str>, text: &str) -> Result<String> {
        let open = |a: &Asking| a.tx.is_some();
        let at = to
            .and_then(|to| self.given.iter().position(|a| a.said.id == to))
            .or_else(|| self.given.iter().rposition(open))
            .ok_or_else(|| anyhow!("没有要回答的消息"))?;
        let (briefs, said): (Vec<usize>, Vec<usize>) =
            (0..=at).filter(|&i| open(&self.given[i])).partition(|&i| self.given[i].is_brief());
        let looked = std::mem::take(&mut self.wake.looked);
        let pages = std::mem::take(&mut self.wake.pages);
        let calls = std::mem::take(&mut self.wake.calls);
        let mut kept_as = None;
        if !briefs.is_empty() {
            let id = self.wake.by.replace(new_id("a")).unwrap_or_else(|| new_id("a"));
            let m = Message {
                id,
                kind: MessageKind::Brief,
                text: text.to_string(),
                at: now_ms(),
                via: crate::store::Via::App,
                images: vec![],
                files: vec![],
                forwarded: None,
                note: String::new(),
                looked: looked.clone(),
                pages: vec![],
                calls: vec![],
            };
            // One is asked for at a time, as of when Janus gathered what it is of.
            self.app.keep_brief(&m, self.given[briefs[0]].said.at)?;
            for &i in &briefs {
                self.given[i].settle(Ok(Some(Answer { reply: m.clone(), deliver: true, with: vec![] })));
            }
            self.replies.push(m.id.clone());
            kept_as = Some(m.id);
        }
        if let Some(&last) = said.last() {
            let id = self.wake.by.replace(new_id("a")).unwrap_or_else(|| new_id("a"));
            let to = &self.given[last].said;
            let m = Message {
                id,
                kind: MessageKind::Reply,
                text: text.to_string(),
                at: now_ms(),
                via: to.via,
                images: vec![],
                files: vec![],
                forwarded: None,
                note: String::new(),
                looked,
                pages,
                calls,
            };
            let others: Vec<String> = said[..said.len() - 1].iter().map(|&i| self.given[i].said.id.clone()).collect();
            let kept = self.app.k.db.add_reply(&to.id, &others, &m)?;
            // An answer went well, whatever comes after it in the run.
            self.app.note_failure(Job::Reply, None);
            for (n, &i) in said.iter().enumerate() {
                let via = self.given[i].said.via;
                // The newest of those that came one way sends it back that way, for all of them.
                let deliver = !said[n + 1..].iter().any(|&j| self.given[j].said.via == via);
                let with = if deliver {
                    said[..n]
                        .iter()
                        .filter(|&&j| self.given[j].said.via == via)
                        .map(|&j| self.given[j].said.id.clone())
                        .collect()
                } else {
                    vec![]
                };
                let answer = kept.then(|| Answer { reply: m.clone(), deliver, with });
                self.given[i].settle(Ok(answer));
            }
            self.replies.push(m.id.clone());
            kept_as = Some(m.id);
        }
        self.app.steward_changed();
        kept_as.ok_or_else(|| anyhow!("没有要回答的消息"))
    }

    /// The run failed with something done since its last answer (it `began` then): a message says so, for what
    /// it did to show under it (`cut_off`). Not for one that was stopped, whose conversation is gone. It answers no
    /// message: those are told what went wrong, and a channel gets that alone.
    fn keep_done(&mut self, began: i64) -> Result<()> {
        let app = self.app;
        let Some(by) = self.wake.by.clone() else { return Ok(()) };
        if !app.k.db.activity_between(began, i64::MAX)?.iter().any(|e| e.by.as_ref() == Some(&by)) {
            return Ok(());
        }
        // Under `doing`'s lock, as clearing the conversation is.
        let _doing = app.state.doing.lock().unwrap();
        let there = |a: &Asking| !a.is_brief() && app.k.db.has_message(&a.said.id).unwrap_or(false);
        if app.state.talking.stops.stopped(self.wake.era) || !self.given.iter().any(there) {
            return Ok(());
        }
        let why = tr!(
            self.l,
            "这一轮出了错，没有答完。出错前已经做了：",
            "Something went wrong before I finished. This was done before that:"
        );
        app.k.db.add_message(&Message {
            looked: std::mem::take(&mut self.wake.looked),
            pages: std::mem::take(&mut self.wake.pages),
            calls: std::mem::take(&mut self.wake.calls),
            ..super::cut_off::cut_off(by, why, now_ms())
        })?;
        app.steward_changed();
        Ok(())
    }
}

impl Steward {
    /// Answer the person's message `said`, once kept, and wait for it (`steward_ask`).
    #[cfg(test)]
    pub(crate) async fn steward_answer(
        self: &Arc<Self>,
        said: &Message,
        still: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<Option<Answer>> {
        self.steward_ask(said, still, None, PATIENCE).answer().await
    }

    /// Put `said`, once kept, in line for the conversation's agent: the one way any message is answered,
    /// from the app or a channel. At once, so messages keep the order they came in, however long the
    /// wait for each answer; decided once its turn comes: none when the conversation was cleared
    /// meanwhile or the caller no longer wants it (`still`). What it `held` is let go once it is
    /// answered or leaves the line. `patience`: how long it may wait for the model's provider.
    // @project-doc docs/domains/20261202-steward.md#context
    pub(crate) fn steward_ask(
        self: &Arc<Self>,
        said: &Message,
        still: impl Fn() -> bool + Send + Sync + 'static,
        held: Option<Raised>,
        patience: Duration,
    ) -> Asked {
        let (tx, rx) = oneshot::channel();
        let asking = Asking { said: said.clone(), still: Box::new(still), tx: Some(tx), held, patience };
        self.state.talking.line.lock().unwrap().push_back(asking);
        self.state.talking.came.notify_one();
        self.drive_conversation_if_idle();
        Asked(rx)
    }

    /// Settle every message waiting in line, unanswered: everything is forgotten.
    pub(crate) fn drop_steward_line(&self) {
        let line = std::mem::take(&mut *self.state.talking.line.lock().unwrap());
        for mut a in line {
            a.settle(Ok(None));
        }
    }

    /// Start a task giving the line to the agent, unless one does.
    fn drive_conversation_if_idle(self: &Arc<Self>) {
        if let Some(driving) = self.state.talking.driving.raise() {
            let app = self.clone();
            tokio::spawn(async move { app.drive_conversation(driving).await });
        }
    }

    /// The next message in line that needs the agent: one answered by Janus (words for a draft or a
    /// proposed routine) is settled on the way. With the agent at a run for messages that came by `joining`, such
    /// words wait for it to end: they may answer what it is writing. So does a message from another chat
    /// channel than one of those: answered together, each channel would get what the other asked.
    fn next_asking(self: &Arc<Self>, joining: Option<&[Via]>) -> Option<Asking> {
        loop {
            let mut a = {
                let mut line = self.state.talking.line.lock().unwrap();
                let to_janus = |m: &Message| crate::projects::to_drafts(m) || crate::routines::to_routines(m);
                let waits = |a: &Asking, with: &[Via]| {
                    let other = |v: &Via| *v != Via::App && a.said.via != Via::App && *v != a.said.via;
                    !a.is_brief() && (to_janus(&a.said) || with.iter().any(other))
                };
                if joining.is_some_and(|with| line.front().is_some_and(|a| waits(a, with))) {
                    return None;
                }
                line.pop_front()?
            };
            if a.is_brief() {
                return Some(a);
            }
            match self.answer_words(&a.said, || (a.still)()) {
                Ok(None) => return Some(a),
                Ok(Some(reply)) => a.settle(Ok(Some(Answer { reply, deliver: true, with: vec![] }))),
                Err(e) => a.settle(Err(e)),
            }
        }
    }

    /// Answer the person's message `said` without the model when it is words to what waits for
    /// them: a draft to dispatch or a proposed routine. A bare yes when both wait goes to the
    /// model, which asks which is meant. None when it is for the model.
    fn answer_words(self: &Arc<Self>, said: &Message, still: impl Fn() -> bool) -> Result<Option<Message>> {
        let before = self.yes_to(said)?;
        let before = before.as_deref();
        if let Some(before) = before.filter(|_| crate::routines::bare_yes(&said.text)) {
            let routines = self.proposals()?.iter().filter(|r| r.said == before).count();
            if routines > 0 && self.drafts_waiting_for(before)? > 0 {
                return Ok(None);
            }
        }
        match self.answer_draft_words(said, before, &still)? {
            Some(reply) => Ok(Some(reply)),
            None => self.answer_routine_words(said, before, &still),
        }
    }

    /// The person's message that a bare yes in `said` answers the answer to: the one before it,
    /// said where that was, and only when that answer asked nothing else and no run or chat has asked
    /// them anything since.
    fn yes_to(&self, said: &Message) -> Result<Option<String>> {
        let earlier = self.k.db.messages(said.at - YES_WITHIN)?;
        let before = earlier.iter().rev().find(|m| m.kind == MessageKind::User && m.at < said.at && m.id != said.id);
        let asked = |b: &Message| {
            earlier.iter().any(|m| {
                m.kind == MessageKind::Reply
                    && m.at >= b.at
                    && m.at <= said.at
                    && (m.text.contains('?') || m.text.contains('？'))
            })
        };
        let Some(before) = before.filter(|b| b.via == said.via && !asked(b)) else { return Ok(None) };
        let since = |m: &&Message| m.kind == MessageKind::Team && m.at >= before.at && m.at <= said.at;
        let since: Vec<&str> = earlier.iter().filter(since).map(|m| m.id.as_str()).collect();
        if self.k.db.team_messages_of(&since)?.iter().any(|t| t.kind.asks()) {
            return Ok(None);
        }
        Ok(Some(before.id.clone()))
    }

    /// Give the line to the agent until it is empty (`driving` held meanwhile). A message that
    /// joined as it let go starts another task; one that panicked lets go too, and the next
    /// message starts the line again.
    async fn drive_conversation(self: Arc<Self>, driving: Raised) {
        loop {
            let first = self.next_asking(None);
            let Some(first) = first else {
                drop(driving);
                if !self.state.talking.line.lock().unwrap().is_empty() {
                    self.drive_conversation_if_idle();
                }
                return;
            };
            let mut batch = vec![first];
            while let Some(a) = self.next_asking(Some(&batch.iter().map(|a| a.said.via).collect::<Vec<_>>())) {
                batch.push(a);
            }
            if let Err(e) = self.conversation_run(batch).await {
                janus_base::config::log(format!("管家没能回答：{e:#}"));
            }
        }
    }

    /// One run of the agent for `batch` and whatever is put into it meanwhile: each answered or
    /// told what went wrong; those turned away go back to the head of the line.
    async fn conversation_run(self: &Arc<Self>, mut batch: Vec<Asking>) -> Result<()> {
        let failed = |batch: &mut Vec<Asking>, why: String| {
            for a in batch.iter_mut() {
                a.settle(Err(anyhow!("{why}")));
            }
        };
        // Before the consent is read: one withdrawn after that stops this run.
        let era = self.state.talking.stops.times();
        let settings = match self.steward_set_up() {
            Ok(s) => s,
            Err(e) => {
                failed(&mut batch, format!("{e:#}"));
                return Ok(());
            }
        };
        {
            // Under `doing`'s lock, as clearing the conversation is: it comes whole before this
            // run, which then finds its messages gone, or after it is marked begun.
            let mut doing = self.state.doing.lock().unwrap();
            batch.retain_mut(|a| {
                let here = self.still_asked(a);
                if !here {
                    a.settle(Ok(None));
                }
                here
            });
            if batch.is_empty() {
                return Ok(());
            }
            doing.front = Some(crate::agent::work::Begun { job: job_of(&batch), at: now_ms() });
        }
        let _done = self.awake(true);
        let l = self.k.language();
        let said = batch.iter().rev().find(|a| !a.is_brief()).map(|a| a.said.clone());
        let mut wake = Wake::new(task_of(&batch), Some(new_id("a")), said);
        wake.era = era;
        let began = now_ms();
        let model = settings.model.clone();
        let mut talk = RunTalk { app: self, wake, l, model, given: batch, sent: vec![], late: vec![], replies: vec![] };
        let ended = self.conversation_turn(&settings, l, &mut talk).await;
        let mut back: Vec<Asking> = talk.sent.drain(..).chain(talk.late.drain(..)).collect();
        let outcome = match ended {
            Ok(Ended::Done(_)) => Ok(()),
            Ok(Ended::Failed(why)) => Err(settings.model_error(&why, l).into()),
            Err(e) => Err(e),
        };
        let asked_brief = talk.given.iter().any(Asking::is_brief);
        let asked_person = talk.given.iter().any(|a| !a.is_brief());
        match &outcome {
            Ok(()) => {
                // The ask for the brief taken in and never answered: no brief, said so.
                let unwritten = anyhow!("管家这一轮没有写出简报");
                let mut brief_unwritten = false;
                for a in talk.given.iter_mut().filter(|a| a.is_brief() && a.tx.is_some()) {
                    a.settle(Err(anyhow!("{unwritten}")));
                    brief_unwritten = true;
                }
                // The person's taken in after its last answer and given none: answered with
                // nothing, as a run that ends without words.
                if talk.given.iter().any(|a| a.tx.is_some())
                    && let Err(e) = talk.keep_reply(None, "")
                {
                    janus_base::config::log(format!("管家的回答没有存下：{e:#}"));
                }
                if asked_person {
                    self.note_failure(Job::Reply, None);
                }
                if brief_unwritten {
                    self.note_failure(Job::Brief, Some(&unwritten));
                }
            }
            Err(e) => {
                if let Err(e) = talk.keep_done(began) {
                    janus_base::config::log(format!("管家出错前做了的事没有写进对话：{e:#}"));
                }
                for a in talk.given.iter_mut() {
                    a.settle(Err(janus_base::problem::copied(e)));
                }
                if asked_brief {
                    self.note_failure(Job::Brief, Some(e));
                }
                if asked_person {
                    self.note_failure(Job::Reply, Some(e));
                }
            }
        }
        // Those not taken in are next.
        if !back.is_empty() {
            let mut line = self.state.talking.line.lock().unwrap();
            for a in back.drain(..).rev() {
                line.push_front(a);
            }
        }
        outcome
    }

    /// Start the run: the agent (started when there is none, or the one there is ended), what
    /// came into the conversation since it last looked, and the messages given; then answer its
    /// lines.
    /// An error when the process failed: it is ended, and the next run starts another.
    async fn conversation_turn(
        self: &Arc<Self>,
        settings: &crate::Settings,
        l: Lang,
        talk: &mut RunTalk<'_>,
    ) -> Result<Ended> {
        let key = self.steward_key(settings)?;
        let era = talk.wake.era;
        let levels = self.levels_for(settings).await;
        let kept = self.state.talking.session.lock().unwrap().take();
        let kept =
            kept.filter(|s| s.era == era && s.model == settings.model_asked() && s.levels == levels && s.lang == l);
        let kept = kept.and_then(|mut s| s.process.alive().then_some(s));
        let mut session = match kept {
            Some(s) => s,
            None => {
                let app = self.clone();
                let dir =
                    tokio::task::spawn_blocking(move || app.ensure_sidecar(crate::sidecar::NeededBy::Person)).await??;
                let mut process = self.spawn_sidecar(&dir)?;
                let summary = self.k.db.conversation()?.summary.map(|s| s.text);
                let mut compaction = prompts::compaction(l, true);
                compaction["idleMs"] = json!(self.cfg.fold_after.as_millis() as u64);
                let start = self
                    .sidecar_start(
                        settings,
                        &key,
                        json!({
                            "conversation": true,
                            "summary": summary,
                            "compaction": compaction,
                            // For its folds between runs; each run says its own.
                            "patience": crate::sidecar::patience(PATIENCE),
                        }),
                    )
                    .await;
                process.send(&start).await;
                // As it was started: the levels are found once its runtime is installed, the
                // first time.
                let levels = self.levels_for(settings).await;
                Session {
                    process,
                    era,
                    model: settings.model_asked(),
                    levels,
                    lang: l,
                    known: HashSet::new(),
                    read: HashSet::new(),
                }
            }
        };
        // The items it read in runs before stay citable.
        talk.wake.read.extend(std::mem::take(&mut session.read));
        let (system, tools) = self.steward_system(talk.wake.job(), settings, l).await?;
        let words: Vec<String> = talk.given.iter().filter(|a| !a.is_brief()).map(|a| a.said.words()).collect();
        let (now, pages) = self.conversation_now(&words.join("\n"), l)?;
        talk.wake.pages = pages;
        let given: HashSet<String> = talk.given.iter().map(|a| a.said.id.clone()).collect();
        let newest = talk.given.iter().map(|a| (a.said.at, a.said.id.clone())).max().unwrap_or_default();
        let conversation = self.k.db.conversation()?;
        let mut before = vec![];
        for m in self.k.db.conversation_messages(&conversation)? {
            // A message the person wrote after these waits for its own turn.
            let later = m.kind == MessageKind::User && (m.at, m.id.clone()) > newest;
            if given.contains(&m.id) || later || !session.known.insert(m.id.clone()) {
                continue;
            }
            let text = prompts::with_attached(l, &m, None);
            // A run's message is Janus passing its words on: neither the person's nor the
            // steward's own, so the model never takes it for what the person said.
            let (role, text) = match m.kind {
                MessageKind::User => ("user", text),
                MessageKind::Team => ("notice", prompts::run_notice(l, &text)),
                MessageKind::Routine => ("notice", prompts::routine_notice(l, &text)),
                MessageKind::CutOff => ("notice", self.cut_off_notice(&m, l)?),
                MessageKind::Reply
                | MessageKind::Brief
                | MessageKind::Due
                | MessageKind::Trouble
                | MessageKind::Upgrade => ("assistant", text),
            };
            before.push(json!({ "id": m.id, "role": role, "text": text }));
        }
        let messages: Vec<Value> = talk.given.iter().map(|a| self.said_line(&a.said, l)).collect();
        session.known.extend(given);
        let patience = crate::sidecar::patience(talk.given.iter().map(|a| a.patience).min().unwrap_or(PATIENCE));
        let prompt = json!({ "type": "prompt", "system": system, "tools": tools, "before": before, "now": now, "messages": messages, "patience": patience });
        let stops = &self.state.talking.stops;
        let ended = if stops.stopped(era) {
            Err(anyhow!("已停止"))
        } else {
            session.process.send(&prompt).await;
            self.drive_sidecar(&mut session.process, talk, stops.wait(era)).await
        };
        session.known.extend(talk.given.iter().map(|a| a.said.id.clone()));
        session.known.extend(talk.replies.iter().cloned());
        session.read = std::mem::take(&mut talk.wake.read);
        // A process whose run failed is not used again (its context may hold half a run, and
        // what it read goes with it).
        if matches!(ended, Ok(Ended::Done(_))) {
            self.keep_steward_agent(session);
        }
        ended
    }

    /// Let the agent wait for the next run, where it folds its context when nobody asks: only while
    /// the conversation goes on and it is what the settings now ask for, or it would go on sending
    /// the conversation where the person no longer has it sent. Looked at under the session's
    /// lock: a save meanwhile is seen here, or finds the agent there (`renew_steward_agent`).
    fn keep_steward_agent(&self, session: Session) {
        let mut waiting = self.state.talking.session.lock().unwrap();
        if !self.state.talking.stops.stopped(session.era)
            && self.steward_set_up().is_ok_and(|s| s.model_asked() == session.model)
        {
            *waiting = Some(session);
        }
    }

    /// End the agent waiting between runs, with the fold it is at: what it was started with changed. A run under way goes on to its answer, and then ends its agent itself
    /// (`keep_steward_agent`).
    pub(crate) fn renew_steward_agent(&self) {
        drop(self.state.talking.session.lock().unwrap().take());
    }

    /// Whether `a` is still to be given to the agent: the person's message is still there (not
    /// cleared) and the caller still wants its answer. The ask for the brief always is.
    fn still_asked(&self, a: &Asking) -> bool {
        a.is_brief() || (self.k.db.has_message(&a.said.id).unwrap_or(false) && (a.still)())
    }

    /// A message as the agent takes it: the person's words (with where they came from and
    /// what came with them) and the pictures, or Janus's ask for the brief.
    fn said_line(&self, said: &Message, l: Lang) -> Value {
        json!({
            "id": said.id,
            "text": prompts::reply(l, said, &self.files_of(&said.id)),
            "images": self.steward_images_of(said),
        })
    }

    /// End the conversation's agent: the conversation was cleared or forgotten, or the consent
    /// withdrawn. A run under way stops, and keeps nothing more.
    pub(crate) fn end_steward_conversation(&self) {
        self.state.talking.stops.stop();
        drop(self.state.talking.session.lock().unwrap().take());
        // The library's servers it started stop with it; a next conversation starts them again.
        self.state.router.stop_all();
    }
}

/// What a run for `batch` is at: answering the person when any of it is theirs, else writing the
/// brief.
fn job_of(batch: &[Asking]) -> Job {
    if batch.iter().all(Asking::is_brief) { Job::Brief } else { Job::Reply }
}

/// What a turn answering `batch` does.
fn task_of(batch: &[Asking]) -> Task {
    match job_of(batch) {
        Job::Brief => Task::Brief,
        _ => Task::Reply,
    }
}
