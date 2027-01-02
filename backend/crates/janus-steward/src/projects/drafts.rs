//! Drafts: the goal the steward writes waits for the person's go, given in the app or in their own
//! words (「派3」), which Janus reads before the model wakes; sent, it goes with the person's words as they
//! were to whom `Steward::goes_to` says: as the first message of a chat with 项目主控 or an Agent, or as a
//! goal of a team's; or it is declined or runs out. In a project whose work the person lets go without asking
//! (`Settings::auto_dispatch`) it goes at once, and waits as a draft only when it could not start.

use super::handed::{names, with_names, without};
use super::*;
use crate::store::StewardDb;
use crate::store::files::HandedFile;
use crate::store::projects::StewardProjectsDb;
use janus_base::zh;
use janus_kernel::records::RecordsDb;
use janus_model::dispatch::Passed;

/// Whether `said` may be words to the drafts, which Janus answers, not the model: read in their
/// turn, after what came before them.
pub(crate) fn to_drafts(said: &Message) -> bool {
    said.only_words() && draft_words(&said.text).is_some()
}

/// What the person's words say to the drafts: send or not (`true` sends), the draft numbered, or
/// the only one; none when they say neither.
pub(super) fn draft_words(text: &str) -> Option<(bool, Option<i64>)> {
    let t = text.trim().trim_end_matches(|c: char| "。！!.~～ ".contains(c)).to_lowercase();
    let (go, rest) = if let Some(r) = t.strip_prefix("不派").or_else(|| t.strip_prefix("skip")) {
        (false, r)
    } else if let Some(r) =
        t.strip_prefix("派").or_else(|| t.strip_prefix("dispatch")).or_else(|| t.strip_prefix("send"))
    {
        (true, r)
    } else {
        return matches!(
            t.as_str(),
            "好" | "好的"
                | "可以"
                | "确认"
                | "确认草稿"
                | "确认以上草稿"
                | "确认这份草稿"
                | "行"
                | "ok"
                | "yes"
        )
        .then_some((true, None));
    };
    match rest.trim().trim_start_matches('#').trim() {
        "" | "吧" | "出" | "出去" | "it" => Some((go, None)),
        n => n.parse().ok().map(|n| (go, Some(n))),
    }
}

/// The draft `said` answers among the `recent` ones (oldest first): the newest numbered `code`,
/// whether or not it still waits (`open`), or with no number the only draft still waiting,
/// written for the person's message just `before`; `Some(None)` when no draft has that number,
/// none when a bare answer is not about the drafts. Only drafts there by the time they said it
/// count; one written in the same millisecond was there first, since the person answers drafts
/// they have seen.
pub(super) fn draft_meant(
    recent: Vec<Dispatch>,
    open: impl Fn(&Dispatch) -> bool,
    code: Option<i64>,
    said: &Message,
    before: Option<&str>,
) -> Option<Option<Dispatch>> {
    let mut seen = recent.into_iter().filter(|d| d.created_at <= said.at);
    match code {
        Some(n) => Some(seen.rfind(|d| d.code == Some(n))),
        None => {
            let mut waiting: Vec<Dispatch> = seen.filter(|d| open(d)).collect();
            let said_before = waiting.first().and_then(|d| d.asked.said()).map(|m| m.id.as_str());
            (waiting.len() == 1 && before.is_some() && before == said_before).then(|| waiting.pop())
        }
    }
}

/// Where the person said it, in words.
pub(super) fn via_name(via: Via, l: Lang) -> String {
    match via {
        Via::Channel(kind) => kind.name(l).into(),
        Via::App => tr!(l, "Janus 应用", "the Janus app"),
    }
}

/// The person's words as a goal or a message passed on quotes them: where and when, as they were.
pub(super) fn quoted(words: &str, via: Via, at: i64, c: &Clock, l: Lang) -> String {
    let words = if words.trim().is_empty() { tr!(l, "[只有图片]", "[pictures only]") } else { words.trim().into() };
    let (via, at) = (via_name(via, l), c.format(at, "%m-%d %H:%M"));
    tr!(l, "（{via}，{at}）「{words}」", "({via}, {at}) \"{words}\"")
}

/// What whoever does it reads first: what the steward wrote and the person's words as Janus copied
/// them, each said for what it is. A follow-up's is the goal the person read and sent, as it is.
pub(super) fn goal_text(d: &Dispatch, c: &Clock, l: Lang) -> String {
    let Some(said) = d.asked.said() else { return d.goal.trim().to_string() };
    let words = quoted(&said.words, said.via, said.at, c, l);
    tr!(
        l,
        "{}\n\n（以上是用户的管家写的，只说要什么；其中的背景是它的推测，可能不准，拿不准的问用户。怎么做、怎么拆、做多大由你判断。）\n\n用户的原话，经管家转来；和上面写的冲突时以原话为准：\n{words}",
        "{}\n\n(The person's steward wrote the above. It says only what is wanted; any background in it is its guess, maybe wrong: ask the person when unsure. How to do it, how to split it and how big to make it is yours to judge.)\n\nThe person's own words, passed on by their steward; where the above disagrees, these win:\n{words}",
        d.goal.trim()
    )
}

/// `goal_text` by whose each part is, and the files with it by name: of a follow-up's, all of it is the goal.
pub(super) fn passed_of(d: &Dispatch, l: Lang) -> Option<Passed> {
    let said = d.asked.said()?;
    Some(Passed { text: with_names(d.goal.trim(), &d.files, l), words: said.words.trim().to_string() })
}

/// A draft the person dispatches (`POST /api/steward/dispatches/{id}/send`): the goal as they
/// edited it, the project it is done in (its id; empty for a temporary chat) and who does it; none of
/// each to send it as written. Moved to another project, one for an Agent or a team needs `who` said again.
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DraftSend {
    pub goal: Option<String>,
    pub project: Option<String>,
    pub who: Option<Who>,
}

/// `to`, unless it is a team with no project to work in.
pub(crate) fn fitting(to: DispatchTo) -> Result<DispatchTo> {
    if to.project.is_empty() && to.target() == DispatchTarget::Team {
        bail!("临时对话只能和一个人：交给团队要选一个项目");
    }
    Ok(to)
}

/// What the person replies to have draft `code` go, word for word as `draft_words` reads it.
pub(super) fn dispatch_reply(code: i64, l: Lang) -> String {
    match l {
        Lang::Zh => format!("派{code}"),
        Lang::En => format!("dispatch {code}"),
    }
}

impl Steward {
    /// Hand off what the person's message asks, as the model wrote it (`ask`): a draft for their
    /// go, or at once in a project whose work goes without it, unless they only passed on somebody
    /// else's words. `files` go with it. Which of the two is read here from the person's settings, never from what the
    /// model says.
    // @project-doc docs/domains/20261206-steward_projects.md#auto_dispatch
    pub(super) fn dispatch(
        self: &Arc<Self>,
        wake: &Wake,
        ask: &DispatchArgs,
        files: Vec<HandedFile>,
        l: Lang,
    ) -> Result<String> {
        let _one = self.state.dispatching.lock().unwrap();
        let said = answering(wake)?;
        // As the settings are now: one turned off, or the consent withdrawn, since the call began
        // sends nothing.
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家的同意已经撤回");
        }
        fn given(s: &Option<String>) -> Option<&str> {
            s.as_deref().map(str::trim).filter(|s| !s.is_empty())
        }
        let goal = ask.goal.trim();
        if goal.is_empty() {
            bail!("goal 要写");
        }
        if goal.chars().count() > GOAL_MAX {
            bail!("goal 最多 {GOAL_MAX} 字：只写用得上的");
        }
        let project = given(&ask.project).map(|name| self.project_named(name)).transpose()?;
        let project = project.map(|p| p.id).unwrap_or_default();
        let asked = given(&ask.to).map(|named| self.library.who_for_work(named, l)).transpose()?;
        // Who it goes to is kept in the draft: a default changed meanwhile does not change it.
        let to = DispatchTo { who: self.goes_to(&project, asked)?, project };
        let now = now_ms();
        // One a Janus that stopped left going is settled before it is told of: this message may be
        // answered again after a restart.
        self.settle_drafts_left_going()?;
        if let Some(d) = self.k.db.dispatch_for(&said.id, &to)? {
            let again = tr!(
                l,
                "这条消息已经交给过它，没有再派：",
                "This message went there already, and is not handed out again: "
            );
            return Ok(format!("{again}{}", self.dispatch_line(&d, l)?));
        }
        let mut d = Dispatch {
            id: new_id("d"),
            asked: Asked::Message(Said { id: said.id.clone(), via: said.via, at: said.at, words: said.words() }),
            to,
            goal: goal.to_string(),
            state: DispatchState::Draft,
            code: None,
            run: None,
            created_at: now,
            decided_at: None,
            chat_sends: 0,
            files,
        };
        let failed = if s.auto_dispatches(&d.to.project) && !forwarded(said) {
            // Kept from the first as going, under the id its run or chat will have: stopped half
            // way, it is settled as a claimed draft is, and never started twice.
            let run = new_id("r");
            d.state = DispatchState::Sending;
            d.run = Some(run.clone());
            d.decided_at = Some(now);
            d.chat_sends = i64::from(d.to.target() == DispatchTarget::Chat);
            self.k.db.put_dispatch(&d)?;
            let gone = self.start_claimed(&d, &run, wake.by.clone());
            // Read again: started or not is what is kept, not what the start answered.
            d = self.k.db.dispatch(&d.id)?.context("派活的记录没有存下")?;
            match gone {
                Err(e) if d.state == DispatchState::Draft => Some(e),
                // Neither started nor waiting for the person: the next check settles it.
                Err(e) if self.k.db.record(&run)?.is_none() => return Err(e),
                _ => {
                    self.steward_changed();
                    let line = self.dispatch_line(&d, l)?;
                    return Ok(tr!(
                        l,
                        "已经派出，不是草稿：用户让你在这个项目里直接开工。{line}告诉用户派了什么、交给谁，要停就跟你说。",
                        "It went, and is no draft: the person lets you start work directly in this project. {line} Tell the person what went and to whom, and that they can tell you to stop it."
                    ));
                }
            }
        } else {
            // One past those of the drafts written within a draft's life, sent or not: a number the
            // person read is not another draft's while it could still be sent.
            d.code = Some(self.k.db.next_draft_code(now - DRAFT_LIFE)?);
            self.k.db.put_dispatch(&d)?;
            None
        };
        let drafted = DraftedLog {
            dispatch: d.id.clone(),
            to: self.passed(&d, self.k.language()),
            goal: goal_title(goal),
            code: d.code.context("草稿没有编号")?,
        };
        log(self, wake, ActivityData::Drafted(drafted))?;
        self.steward_changed();
        let line = self.dispatch_line(&d, l)?;
        Ok(match failed {
            Some(e) => tr!(
                l,
                "没能直接派出：{e:#}。改成了草稿，把原因也告诉用户。{line}",
                "It could not go at once: {e:#}. It is a draft now; tell the person why too. {line}"
            ),
            None => line,
        })
    }

    /// Start `d`, kept as going, as chat or goal run `run`, and log it under message `by`. One that
    /// fails to start waits for the person's go and is not tried again: mostly no agent can be used
    /// or the folder is gone, which another try would not change.
    fn start_claimed(self: &Arc<Self>, d: &Dispatch, run: &str, by: Option<String>) -> Result<()> {
        let said = match d.asked.said() {
            Some(m) => self.k.db.message(&m.id)?,
            None => None,
        };
        let started = self.room_for(d, run).and_then(|()| {
            let l = self.k.language();
            let (here, gone) = self.files_left(d)?;
            let d = &Dispatch { files: here, ..d.clone() };
            let files = self.copy_files(&d.files, &self.dirs_of(d, run), l)?;
            let told = format!("{}{}", files.told, without(&gone, l));
            match d.to.target() {
                DispatchTarget::Chat => self.start_dispatch_chat(d, run, said.as_ref(), &told)?,
                DispatchTarget::Team => self.queue_dispatch(d, run, said.as_ref(), &told)?,
            }
            files.taken();
            Ok(d.files.clone())
        });
        let went = match started {
            Ok(files) => files,
            Err(e) => {
                janus_base::config::logged(self.k.db.reopen_draft(&d.id, now_ms() - DRAFT_LIFE), "draft not reopened");
                return Err(e);
            }
        };
        self.k.db.draft_went(&d.id, &went)?;
        let dispatched = DispatchedLog {
            from: DispatchedFrom::Dispatch(d.id.clone()),
            run: run.to_string(),
            to: self.passed(d, self.k.language()),
            goal: goal_title(&d.goal),
        };
        log_by(self, ActivityData::Dispatched(dispatched), by)
    }

    /// Whether what `d` hands an Agent or a team may start as `but`, or go on as it: outside a Git
    /// repository one piece at a time is done in the folder. The project hub changes nothing itself.
    pub(super) fn room_for(&self, d: &Dispatch, but: &str) -> Result<()> {
        if d.to.project.is_empty() || self.is_project_hub(&d.to.who)? {
            return Ok(());
        }
        match self.ports.solos.folder_taken(&d.to.project, but)? {
            Some(taken) => {
                bail!(zh!("这个项目的文件夹不是 Git 仓库，一次只能做一件：{taken}还在做，等它做完或停下再派"))
            }
            None => Ok(()),
        }
    }

    /// Put `d` on its project's queue as goal run `run`, for the team it is for, with the pictures of the
    /// person's message `said`, and what is said of the files that go with it (`files`).
    fn queue_dispatch(&self, d: &Dispatch, run: &str, said: Option<&Message>, files: &str) -> Result<()> {
        let l = self.k.language();
        let goal = NewGoal {
            project: d.to.project.clone(),
            who: d.to.who.clone(),
            goal: format!("{}{files}", goal_text(d, &self.k.clock(), l)),
            passed: passed_of(d, l),
            images: said.map(|m| self.steward_images_of(m)).unwrap_or_default(),
            origin: Origin::Steward { key: d.id.clone() },
            ..NewGoal::default()
        };
        self.ports.runs.enqueue_now(run, goal)
    }

    /// What became of `d`, for the model to tell the person: its id, and where it went.
    pub(super) fn dispatch_line(&self, d: &Dispatch, l: Lang) -> Result<String> {
        let to = self.passed(d, l);
        // One that went has copies of its own, whatever became of the conversation since.
        let files = if d.state == DispatchState::Draft { self.files_left(d)?.0 } else { d.files.clone() };
        let place = match files.is_empty() {
            true => to.place(l),
            false => tr!(l, "{}，带上文件{}", "{}, with the files {}", to.place(l), names(&files, l)),
        };
        // Asked for in a channel, it goes where what is not asked for right then goes.
        let push = if d.asked.via() == Via::App { None } else { self.push_to()? };
        let back = match push {
            Some(kind) => tr!(l, "对话和{}", "the conversation and {}", kind.name(l)),
            None => tr!(l, "对话", "the conversation"),
        };
        Ok(match (d.state, &d.run, d.code) {
            (DispatchState::Sending | DispatchState::Dispatched, Some(run), _) => {
                let state = self.k.db.record(run)?.map(|r| self.state_line(&r, l)).transpose()?.unwrap_or_default();
                let went = tr!(l, "{run}，{place}，{state}。", "{run}, {place}, {state}.");
                let next = match d.to.target() {
                    DispatchTarget::Team => tr!(
                        l,
                        "它提问、交付或失败时，Janus 会写进{back}，不用你告诉用户怎么跟进。",
                        " When it asks, delivers or fails, Janus writes it into {back}; no need to tell the person how to follow it."
                    ),
                    DispatchTarget::Chat => tr!(
                        l,
                        "它每答完一轮，Janus 会把它最后说的写进{back}，不用你告诉用户怎么跟进；用户在那个对话里自己说了话就不再写。",
                        " Each time it finishes a turn, Janus writes what it said last into {back}; no need to tell the person how to follow it. Once the person speaks in that chat, it writes no more."
                    ),
                };
                format!("{went}{next}")
            }
            (DispatchState::Draft, _, Some(code)) => tr!(
                l,
                "已起草，草稿 {code}，{place}；用户确认才派出。告诉用户：在应用里点「派出」，或回复「{reply}」；不要说已经派出。这条回答里不要提问（包括问要不要派）：回答里有问号时，用户只回「好」不算派出，要回「{reply}」。",
                "Drafted: draft {code}, {place}; it goes once the person says so. Tell the person: press Dispatch in the app, or reply \"{reply}\"; do not say it went. Ask nothing in this answer (not even whether to dispatch it): when the answer has a question mark, a bare \"ok\" does not dispatch it, \"{reply}\" does.",
                reply = dispatch_reply(code, l)
            ),
            _ => tr!(l, "用户说过这件事不派了（{place}）。", "The person said this does not go ({place})."),
        })
    }

    /// Whether draft `d` may still go: not decided, not too old, and its project still there.
    pub(crate) fn draft_open(&self, d: &Dispatch, now: i64) -> bool {
        d.state == DispatchState::Draft && now - d.created_at < DRAFT_LIFE && self.place_there(&d.to.project)
    }

    /// Where draft `d` went as run or chat `run`, and how that stands: 「交给 X 的项目主控，进行中。」.
    pub(super) fn went_to(&self, d: &Dispatch, run: &str, l: Lang) -> Result<String> {
        let to = self.passed(d, l).goes(l);
        let state = match self.k.db.record(run)? {
            Some(r) => self.state_line(&r, l)?,
            None => tr!(l, "已经删了", "deleted since"),
        };
        Ok(tr!(l, "{to}，{state}。", "{to}, {state}."))
    }

    /// Why draft `d`, which the person named, no longer waits: sent (where to), not sent, its
    /// project gone, or too old.
    pub(crate) fn draft_gone(&self, d: &Dispatch, l: Lang) -> Result<String> {
        let code = d.code.unwrap_or_default();
        Ok(match (d.state, &d.run) {
            (DispatchState::Sending | DispatchState::Dispatched, Some(run)) => {
                tr!(l, "草稿 {code} 已经派出了：{}", "Draft {code} went already: {}", self.went_to(d, run, l)?)
            }
            (DispatchState::Declined, _) => tr!(l, "草稿 {code} 已经不派了。", "Draft {code} was dropped."),
            _ if !self.place_there(&d.to.project) => {
                tr!(l, "草稿 {code} 的项目已经删除，不能派了。", "Draft {code} cannot go: its project was deleted.")
            }
            _ => tr!(
                l,
                "草稿 {code} 等了 24 小时没有派，已经过期；还要做的话再说一次。",
                "Draft {code} waited 24 hours undispatched and lapsed; say it again to have it done."
            ),
        })
    }

    /// The drafts that may still go, oldest first.
    pub(crate) fn open_drafts(&self) -> Result<Vec<Dispatch>> {
        let now = now_ms();
        Ok(self.k.db.drafts()?.into_iter().filter(|d| self.draft_open(d, now)).collect())
    }

    /// Send draft `d` (with what the person edited, if anything), logged under message `by`; the
    /// run's or the chat's id.
    pub(super) fn send_draft(self: &Arc<Self>, d: &Dispatch, edit: &DraftSend, by: Option<String>) -> Result<String> {
        let _one = self.state.dispatching.lock().unwrap();
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家的同意已经撤回");
        }
        // As it is now, not as the caller read it: declined meanwhile, it does not go.
        let mut d = self.k.db.dispatch(&d.id)?.context("没有这个草稿")?;
        if !self.draft_open(&d, now_ms()) {
            bail!("这个草稿已经过期或处理过了");
        }
        if let Some(g) = edit.goal.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
            if g.chars().count() > GOAL_MAX {
                bail!("目标最多 {GOAL_MAX} 字");
            }
            d.goal = g.to_string();
        }
        // The person may pick any project of theirs: they send it themselves.
        let was = std::mem::take(&mut d.to.project);
        d.to.project = match edit.project.as_deref().map(str::trim) {
            None => was.clone(),
            Some("") => String::new(),
            Some(id) => self.library.find_project(id)?.context("没有这个项目")?.id,
        };
        // Whom it was for holds where it was written; elsewhere the person says who again, and work for the
        // project hub is for whoever takes work on there.
        let project_hub = self.is_project_hub(&d.to.who)?;
        let who = match &edit.who {
            Some(who) => Some(who.clone()),
            None if project_hub => None,
            None if d.to.project == was => Some(d.to.who.clone()),
            None => {
                bail!(zh!(
                    "草稿换了项目，原来是交给{}的：请选在这里交给谁",
                    self.who_name(&d.to.who, self.k.language())
                ))
            }
        };
        d.to.who = self.goes_to(&d.to.project, who)?;
        // Claimed under the id its chat will have, before it is started: one that fails
        // to start waits again, and one that started is never started twice, even when what
        // follows is not written down (`settle_sending_drafts` finds it by that id).
        let run = new_id("r");
        if !self.k.db.claim_draft(&d, &run, now_ms())? {
            bail!("这个草稿已经处理过了");
        }
        self.start_claimed(&d, &run, by)?;
        Ok(run)
    }

    /// The person sends draft `id` from `from`, by its button (`edit`: what they changed of it). A line of
    /// Janus's in the conversation says so, as it does for 「派N」, so the agent, which reads the
    /// conversation, does not take the draft for one still waiting.
    pub fn send_steward_draft(self: &Arc<Self>, id: &str, edit: DraftSend, from: Via) -> Result<Value> {
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        let note = new_id("a");
        let run = self.send_draft(&d, &edit, Some(note.clone()))?;
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        let l = self.k.language();
        let code = d.code.unwrap_or_default();
        let place = match from {
            Via::App => l.pick("应用", "the app"),
            Via::Channel(kind) => kind.name(l),
        };
        let m = Message {
            id: note,
            kind: MessageKind::Reply,
            text: tr!(
                l,
                "草稿 {code} 已在{place}里派出：{}。",
                "Draft {code} was dispatched from {place}: {}.",
                self.passed(&d, l).goes(l)
            ),
            at: now_ms(),
            via: from,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        // The draft went whatever becomes of the line: its run is there.
        if let Err(e) = self.k.db.add_message(&m) {
            janus_base::config::log(format!("派出草稿的消息没有存下：{e:#}"));
        }
        self.steward_changed();
        Ok(json!({ "run": run }))
    }

    /// The person does not want draft `id` sent.
    pub fn decline_steward_draft(&self, id: &str) -> Result<Value> {
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        if !self.decline_draft(&d)? {
            bail!("这个草稿已经处理过了");
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person wants draft `id` after all, which they had said not to send: it waits for their go again,
    /// as it was and under its number, while it could still go had they said nothing.
    pub fn reopen_steward_draft(&self, id: &str) -> Result<Value> {
        let _one = self.state.dispatching.lock().unwrap();
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        if d.state != DispatchState::Declined {
            bail!("这个草稿不是不派的，不用放回来");
        }
        let open = Dispatch { state: DispatchState::Draft, ..d };
        if !self.draft_open(&open, now_ms()) {
            bail!("{}", self.draft_gone(&open, self.k.language())?);
        }
        if let Some(said) = open.asked.said()
            && self.k.db.dispatch_for(&said.id, &open.to)?.is_some()
        {
            bail!("这条消息后来已经交给过它，不能再放回这一份");
        }
        if !self.k.db.undecline_draft(id)? {
            bail!("这个草稿已经处理过了");
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Drafts left going, by a Janus that stopped while sending them or could not write down how
    /// it went: dispatched when their run or chat is there, waiting for the person's go when it is
    /// not, one that was to go without it too.
    pub fn settle_sending_drafts(&self) -> Result<()> {
        let _one = self.state.dispatching.lock().unwrap();
        self.settle_drafts_left_going()
    }

    /// Draft `d` does not go: whether it was still waiting.
    pub(super) fn decline_draft(&self, d: &Dispatch) -> Result<bool> {
        let _one = self.state.dispatching.lock().unwrap();
        self.k.db.decline_draft(d, now_ms())
    }

    /// How many drafts written for the person's message `said` still wait for them.
    pub(crate) fn drafts_waiting_for(&self, said: &str) -> Result<usize> {
        let now = now_ms();
        Ok(self.drafts_for(&[said.to_string()])?.iter().filter(|d| self.draft_open(d, now)).count())
    }

    /// The drafts written for the person's messages `said`, waiting or decided, oldest first.
    pub(crate) fn drafts_for(&self, said: &[String]) -> Result<Vec<Dispatch>> {
        let mut recent = self.k.db.dispatches(now_ms() - DISPATCHED_DAYS * DAY)?;
        recent.retain(|d| d.code.is_some() && d.asked.said().is_some_and(|m| said.contains(&m.id)));
        recent.sort_by_key(|d| (d.created_at, d.code));
        Ok(recent)
    }

    /// When the person's message `said` sends a draft or says not to (「派3」, 「不派3」; a bare
    /// 「好」 only for the one draft written for `before`, `yes_to`), do it and answer without
    /// the model, unless the message is gone or the caller no longer wants it (`still`). None when
    /// the message says nothing to the drafts.
    pub(crate) fn answer_draft_words(
        self: &Arc<Self>,
        said: &Message,
        before: Option<&str>,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        let Some((go, code)) = draft_words(&said.text).filter(|_| said.only_words()) else { return Ok(None) };
        // Under `doing`'s lock, as clearing the conversation is: the message is there from this
        // check until its answer is kept.
        let _doing = self.state.doing.lock().unwrap();
        if !(self.k.db.has_message(&said.id)? && still()) {
            return Ok(None);
        }
        let now = now_ms();
        let recent = self.k.db.dispatches(now - DISPATCHED_DAYS * DAY)?;
        let open = |d: &Dispatch| self.draft_open(d, now);
        let Some(d) = draft_meant(recent, open, code, said, before) else { return Ok(None) };
        let l = self.k.language();
        let id = new_id("a");
        let text = match (d, go) {
            (None, _) => tr!(l, "没有编号 {} 的草稿。", "There is no draft {}.", code.unwrap_or_default()),
            (Some(d), _) if !self.draft_open(&d, now) => self.draft_gone(&d, l)?,
            (Some(d), true) => {
                let code = d.code.unwrap_or_default();
                match self.send_draft(&d, &DraftSend::default(), Some(id.clone())) {
                    Ok(_) => {
                        let to = self.passed(&self.k.db.dispatch(&d.id)?.unwrap_or(d), l).goes(l);
                        tr!(l, "已派出草稿 {code}：{to}。", "Draft {code} dispatched: {to}.")
                    }
                    Err(e) => tr!(l, "草稿 {code} 没派出：{e:#}", "Draft {code} was not dispatched: {e:#}"),
                }
            }
            (Some(d), false) => match self.decline_draft(&d)? {
                true => tr!(l, "好，草稿 {} 不派了。", "Fine, draft {} is not dispatched.", d.code.unwrap_or_default()),
                false => tr!(
                    l,
                    "草稿 {} 刚刚处理过了，没有改。",
                    "Draft {} was just dealt with; nothing changed.",
                    d.code.unwrap_or_default()
                ),
            },
        };
        // After the person's message even within its millisecond, so it reads after it.
        let at = now_ms().max(said.at + 1);
        let m = Message {
            id,
            kind: MessageKind::Reply,
            text,
            at,
            via: said.via,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        };
        let kept = self.k.db.add_reply(&said.id, &[], &m)?;
        self.steward_changed();
        Ok(kept.then_some(m))
    }
}
