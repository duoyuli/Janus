//! Drafts: the goal the steward writes for a team or a chat waits for the person's go, given in
//! the app or in their own words (「派3」), which Janus reads before the model wakes; sent, it goes as
//! a goal run of the team, or as the first message of a chat, with the person's words as they were;
//! or it is declined or runs out.

use super::*;
use crate::steward::store::StewardDb;
use crate::steward::store::teams::StewardTeamsDb;
use crate::team::run::store::RunsDb;
use janus_kernel::records::RecordsDb;

/// Whether `said` may be words to the drafts, which Janus answers, not the model: read in their
/// turn, after what came before them.
pub(in crate::steward) fn to_drafts(said: &Message) -> bool {
    said.images.is_empty() && draft_words(&said.text).is_some()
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
        Via::Wechat => tr!(l, "微信", "WeChat"),
        Via::App => tr!(l, "Janus 应用", "the Janus app"),
    }
}

/// The person's words as a goal or a message to the team quotes them: where and when, as they were.
pub(super) fn quoted(words: &str, via: Via, at: i64, c: &Clock, l: Lang) -> String {
    let words = if words.trim().is_empty() { tr!(l, "[只有图片]", "[pictures only]") } else { words.trim().into() };
    let (via, at) = (via_name(via, l), c.format(at, "%m-%d %H:%M"));
    tr!(l, "（{via}，{at}）「{words}」", "({via}, {at}) \"{words}\"")
}

/// The goal the team's lead or the chat's agent reads: what the steward wrote, the person's words
/// as Janus copied them, and the background the steward added, each said for what it is. A
/// follow-up's is the goal the person read and sent, as it is.
pub(super) fn goal_text(d: &Dispatch, c: &Clock, l: Lang) -> String {
    let Some(said) = d.asked.said() else { return d.goal.trim().to_string() };
    let words = quoted(&said.words, said.via, said.at, c, l);
    let mut t = tr!(
        l,
        "{}\n\n用户的原话，经管家转来；和下面的背景冲突时以原话为准：\n{words}",
        "{}\n\nThe person's own words, passed on by their steward; where the background below disagrees, these win:\n{words}",
        d.goal.trim()
    );
    if !d.context.trim().is_empty() {
        t.push_str(&tr!(
            l,
            "\n\n管家补充的背景（来自它的 Wiki 和读到的内容，是推测，可能不准；拿不准的问用户）：\n{}",
            "\n\nBackground the steward added (from its wiki and what it read: its guess, maybe wrong; ask the person when unsure):\n{}",
            d.context.trim()
        ));
    }
    t
}

/// A draft the person dispatches (`POST /api/steward/dispatches/{id}/send`): the goal as they
/// edited it, and for a chat the project it works in (empty for a directory of its own) and who it
/// is with (an employee, or an Agent itself); none of each to send it as written.
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DraftSend {
    pub goal: Option<String>,
    pub project: Option<String>,
    pub employee: Option<String>,
    pub agent: Option<String>,
}

/// What the steward asks to hand off (`dispatch`): to a team by name or id, or, with no team, to
/// a chat in a project (empty for a directory of its own) with an employee (empty for the Agent
/// the person chatted with last).
pub(super) struct DispatchAsk {
    pub(super) team: String,
    pub(super) project: String,
    pub(super) employee: String,
    pub(super) goal: String,
    pub(super) context: String,
}

impl App {
    pub(super) fn dispatch(self: &Arc<Self>, wake: &Wake, s: &Settings, ask: &DispatchAsk, l: Lang) -> Result<String> {
        let _one = self.steward.dispatching.lock().unwrap();
        let said = answering(wake)?;
        let to = match ask.team.as_str() {
            "" => DispatchTo::Chat {
                project: self.steward_project(s, &ask.project)?,
                with: self.steward_chat_who(&ask.employee)?,
            },
            team => {
                if !ask.project.is_empty() || !ask.employee.is_empty() {
                    bail!("交给团队时不写 project 和 employee；要交给对话就不写 team");
                }
                DispatchTo::Team(self.steward_team(s, team)?.id)
            }
        };
        let (goal, context) = (ask.goal.as_str(), ask.context.as_str());
        if goal.is_empty() {
            bail!("goal 要写");
        }
        if goal.chars().count() > GOAL_MAX || context.chars().count() > CONTEXT_MAX {
            bail!("goal 最多 {GOAL_MAX} 字，context 最多 {CONTEXT_MAX} 字：只写用得上的");
        }
        if let Some(d) = self.k.db.dispatch_for(&said.id, to.team())? {
            let again = match d.to {
                DispatchTo::Team(_) => {
                    tr!(l, "这条消息已经交给过这个团队了。", "This message went to this team already. ")
                }
                DispatchTo::Chat { .. } => {
                    tr!(l, "这条消息已经交给过一个对话了。", "This message went to a chat already. ")
                }
            };
            return Ok(format!("{again}{}", self.dispatch_line(&d, l)?));
        }
        // One past those of the drafts written within a draft's life, sent or not: a number the
        // person read is not another draft's while it could still be sent.
        let top = self.k.db.dispatches(now_ms() - DRAFT_LIFE)?.iter().filter_map(|d| d.code).max();
        let code = top.unwrap_or(0) + 1;
        let d = Dispatch {
            id: new_id("d"),
            asked: Asked::Message(Said { id: said.id.clone(), via: said.via, at: said.at, words: said.text.clone() }),
            to,
            goal: goal.to_string(),
            context: context.to_string(),
            state: DispatchState::Draft,
            code: Some(code),
            run: None,
            created_at: now_ms(),
            decided_at: None,
            chat_sends: 0,
        };
        self.k.db.put_dispatch(&d)?;
        let drafted = DraftedLog { dispatch: d.id.clone(), to: self.passed(&d), goal: goal_title(goal), code };
        log(self, wake, ActivityData::Drafted(drafted))?;
        self.steward_changed();
        self.dispatch_line(&d, l)
    }

    /// Put the goal of `d` on its team's queue as run `run`, with the pictures of the person's
    /// message `said` (none once the conversation was cleared).
    pub(super) fn enqueue_dispatch(&self, d: &Dispatch, run: &str, said: Option<&Message>) -> Result<()> {
        let DispatchTo::Team(team) = &d.to else { bail!("这份草稿是给对话的") };
        let Some(asked) = d.asked.said() else { bail!("跟进不经草稿派给团队") };
        let key = format!("steward:{}", asked.id);
        if self.k.db.dispatched(team, janus_model::record::status::RunOrigin::Steward, &key)?.is_some() {
            bail!("这条消息已经交给过这个团队了");
        }
        let images = said.map(|m| self.steward_images_of(m)).unwrap_or_default();
        let text = goal_text(d, &self.k.clock(), self.k.language());
        self.enqueue_now(run, team, &text, &images, Origin::Steward { key })
    }

    /// What became of `d`, for the model to tell the person.
    pub(super) fn dispatch_line(&self, d: &Dispatch, l: Lang) -> Result<String> {
        let to = self.passed(d).words(l);
        let back = match d.asked.via() {
            Via::Wechat => tr!(l, "对话和微信", "the conversation and WeChat"),
            Via::App => tr!(l, "对话", "the conversation"),
        };
        Ok(match (d.state, &d.run, d.code) {
            (DispatchState::Sending | DispatchState::Dispatched, Some(run), _) => {
                let state = self.k.db.record(run)?.map(|r| self.state_line(&r, l)).unwrap_or_default();
                match d.to {
                    DispatchTo::Team(_) => tr!(
                        l,
                        "已交给{to}（任务 {run}），{state}。团队提问、交付或失败时，Janus 会写进{back}，不用你再告诉用户怎么跟进。",
                        "Passed to {to} (run {run}), {state}. When the team asks, delivers or fails, Janus writes it into {back}; no need to tell the person how to follow it."
                    ),
                    DispatchTo::Chat { .. } => tr!(
                        l,
                        "已开了{to}（{run}），{state}。它每答完一轮，Janus 会把它最后说的写进{back}，不用你再告诉用户怎么跟进；用户在对话里自己说了话就不再写。",
                        "Started {to} ({run}), {state}. Each time it finishes a turn, Janus writes what it said last into {back}; no need to tell the person how to follow it. Once the person speaks in the chat, it writes no more."
                    ),
                }
            }
            (DispatchState::Draft, _, Some(code)) => {
                let what = match &d.to {
                    DispatchTo::Team(_) => tr!(l, "已起草给{to}的目标", "A goal for {to} is drafted"),
                    DispatchTo::Chat { project, with } => {
                        let who = self.chat_who_name(with);
                        let projects = self.steward_projects(&self.steward_settings()?)?;
                        let place = chats::folder_named(&projects, project, l);
                        tr!(
                            l,
                            "已起草：和 {who} 开一个对话，在「{place}」里做",
                            "Drafted: a chat with {who}, working in {place}"
                        )
                    }
                };
                tr!(
                    l,
                    "{what}（草稿 {code}），用户确认才派出。告诉用户：在应用里点「派出」，或回复「派{code}」；不要说已经派出。这条回答里不要提问（包括问要不要派）：回答里有问号时，用户只回「好」不算派出，要回「派{code}」。",
                    "{what} (draft {code}); it goes once the person says so. Tell the person: press Send in the app, or reply \"send {code}\"; do not say it went. Ask nothing in this answer (not even whether to send it): when the answer has a question mark, a bare \"ok\" does not send it, \"send {code}\" does."
                )
            }
            _ => tr!(l, "用户说过这件事不交给{to}。", "The person said this does not go to {to}."),
        })
    }

    /// Whether draft `d` may still go: not decided, not too old, and for a team, the team still
    /// allowed.
    pub(super) fn draft_open(&self, d: &Dispatch, s: &Settings, now: i64) -> bool {
        d.state == DispatchState::Draft && now - d.created_at < DRAFT_LIFE && self.target_open(d, s)
    }

    /// Whether the steward may still reach what `d` goes to: its team, open to it and still
    /// there; a chat always.
    pub(super) fn target_open(&self, d: &Dispatch, s: &Settings) -> bool {
        match &d.to {
            DispatchTo::Team(team) => s.team(team) != TeamAccess::Off && self.library.team(team).is_ok(),
            DispatchTo::Chat { .. } => true,
        }
    }

    /// Where draft `d` went as run or chat `run`, and how that stands: 「交给「X」团队（任务 r），排队中。」.
    pub(super) fn went_to(&self, d: &Dispatch, run: &str, l: Lang) -> Result<String> {
        let to = self.passed(d).words(l);
        let state = match self.k.db.record(run)? {
            Some(r) => self.state_line(&r, l),
            None => tr!(l, "已经删了", "deleted since"),
        };
        Ok(match d.to {
            DispatchTo::Team(_) => tr!(l, "交给{to}（任务 {run}），{state}。", "to {to} (run {run}), {state}."),
            DispatchTo::Chat { .. } => tr!(l, "开了{to}（{run}），{state}。", "as {to} ({run}), {state}."),
        })
    }

    /// Why draft `d`, which the person named, no longer waits: sent (where to), not sent, its
    /// team no longer open, or too old.
    pub(super) fn draft_gone(&self, d: &Dispatch, s: &Settings, l: Lang) -> Result<String> {
        let code = d.code.unwrap_or_default();
        Ok(match (d.state, &d.run) {
            (DispatchState::Sending | DispatchState::Dispatched, Some(run)) => {
                tr!(l, "草稿 {code} 已经派出了：{}", "Draft {code} went already: {}", self.went_to(d, run, l)?)
            }
            (DispatchState::Declined, _) => tr!(l, "草稿 {code} 已经不派了。", "Draft {code} was dropped."),
            _ if !self.target_open(d, s) => tr!(
                l,
                "草稿 {code} 的团队已经删了，或者不再让管家派活，不能派了。",
                "Draft {code} cannot go: its team was deleted or no longer takes work from the steward."
            ),
            _ => tr!(
                l,
                "草稿 {code} 等了 24 小时没有派，已经过期；还要做的话再说一次。",
                "Draft {code} waited 24 hours unsent and lapsed; say it again to have it done."
            ),
        })
    }

    /// The drafts that may still go, oldest first.
    pub(in crate::steward) fn open_drafts(&self, s: &Settings) -> Result<Vec<Dispatch>> {
        let now = now_ms();
        Ok(self.k.db.drafts()?.into_iter().filter(|d| self.draft_open(d, s, now)).collect())
    }

    /// Send draft `d` (with what the person edited, if anything), logged under message `by`; the
    /// run's or the chat's id.
    pub(super) fn send_draft(self: &Arc<Self>, d: &Dispatch, edit: &DraftSend, by: Option<String>) -> Result<String> {
        let _one = self.steward.dispatching.lock().unwrap();
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家的同意已经撤回");
        }
        // As it is now, not as the caller read it: declined meanwhile, it does not go.
        let mut d = self.k.db.dispatch(&d.id)?.context("没有这个草稿")?;
        if !self.draft_open(&d, &s, now_ms()) {
            bail!("这个草稿已经过期或处理过了");
        }
        if let Some(g) = edit.goal.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
            if g.chars().count() > GOAL_MAX {
                bail!("目标最多 {GOAL_MAX} 字");
            }
            d.goal = g.to_string();
        }
        if let DispatchTo::Chat { project, with } = &mut d.to {
            // The person may pick any folder of theirs, and anyone to chat with.
            if let Some(p) = &edit.project {
                *project = match p.trim() {
                    "" => String::new(),
                    typed => self.library.existing_folder(typed)?.to_string_lossy().into_owned(),
                };
            }
            match (edit.employee.as_deref().map(str::trim), edit.agent.as_deref().map(str::trim)) {
                (Some(e), _) if !e.is_empty() => *with = ChatWho::Employee(self.library.employee(e)?.id),
                (_, Some(a)) if !a.is_empty() => *with = ChatWho::Agent(self.agents.agent(a)?.id),
                _ => {}
            }
        } else if edit.project.is_some() || edit.employee.is_some() || edit.agent.is_some() {
            bail!("给团队的草稿只能改目标");
        }
        // Claimed under the id its run or chat will have, before it is started: one that fails
        // to start waits again, and one that started is never started twice, even when what
        // follows is not written down (`settle_sending_drafts` finds it by that id).
        let run = new_id("r");
        if !self.k.db.claim_draft(&d, &run, now_ms())? {
            bail!("这个草稿已经处理过了");
        }
        let said = match d.asked.said() {
            Some(m) => self.k.db.message(&m.id)?,
            None => None,
        };
        let started = match d.to {
            DispatchTo::Team(_) => self.enqueue_dispatch(&d, &run, said.as_ref()),
            DispatchTo::Chat { .. } => self.start_dispatch_chat(&d, &run, said.as_ref()),
        };
        if let Err(e) = started {
            janus_base::config::logged(self.k.db.reopen_draft(&d.id), "draft not reopened");
            return Err(e);
        }
        self.k.db.draft_went(&d.id)?;
        let goal = goal_title(&d.goal);
        let dispatched =
            DispatchedLog { from: DispatchedFrom::Dispatch(d.id.clone()), run: run.clone(), to: self.passed(&d), goal };
        log_by(self, ActivityData::Dispatched(dispatched), by)?;
        Ok(run)
    }

    /// The person sends draft `id` from the app (`edit`: what they changed of it). A line of
    /// Janus's in the conversation says so, as it does for 「派N」, so the agent, which reads the
    /// conversation, does not take the draft for one still waiting.
    pub fn send_steward_draft(self: &Arc<Self>, id: &str, edit: DraftSend) -> Result<Value> {
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        let note = new_id("a");
        let run = self.send_draft(&d, &edit, Some(note.clone()))?;
        let d = self.k.db.dispatch(id)?.context("没有这个草稿")?;
        let l = self.k.language();
        let code = d.code.unwrap_or_default();
        let m = Message {
            id: note,
            kind: MessageKind::Reply,
            text: tr!(
                l,
                "草稿 {code} 已在应用里派出：{}",
                "Draft {code} was sent from the app: {}",
                self.went_to(&d, &run, l)?
            ),
            at: now_ms(),
            via: Via::App,
            images: vec![],
            looked: vec![],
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

    /// Drafts left going, by a Janus that stopped while sending them or could not write down how
    /// it went: dispatched when their run or chat is there, waiting again when it is not.
    pub fn settle_sending_drafts(&self) -> Result<()> {
        let _one = self.steward.dispatching.lock().unwrap();
        self.k.db.settle_sending_drafts()?;
        Ok(())
    }

    /// Draft `d` does not go: whether it was still waiting.
    pub(super) fn decline_draft(&self, d: &Dispatch) -> Result<bool> {
        let _one = self.steward.dispatching.lock().unwrap();
        self.k.db.decline_draft(d, now_ms())
    }

    /// When the person's message `said` sends a draft or says not to (「派3」, 「不派3」; a bare
    /// 「好」 only for the one draft written for their message before), do it and answer without
    /// the model, unless the message is gone or the caller no longer wants it (`still`). None when
    /// the message says nothing to the drafts.
    pub(in crate::steward) fn answer_draft_words(
        self: &Arc<Self>,
        said: &Message,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        let Some((go, code)) = draft_words(&said.text).filter(|_| said.images.is_empty()) else { return Ok(None) };
        // Under `doing`'s lock, as clearing the conversation is: the message is there from this
        // check until its answer is kept.
        let _doing = self.steward.doing.lock().unwrap();
        if !(self.k.db.has_message(&said.id)? && still()) {
            return Ok(None);
        }
        let s = self.steward_settings()?;
        let now = now_ms();
        let recent = self.k.db.dispatches(now - DISPATCHED_DAYS * DAY)?;
        let earlier = self.k.db.messages(said.at - DRAFT_LIFE)?;
        let before = earlier.iter().rev().find(|m| m.kind == MessageKind::User && m.at < said.at && m.id != said.id);
        // A bare yes answers only the answer to the message before, said where that was, and
        // only when that answer asked nothing else.
        let asked = |b: &Message| {
            earlier.iter().any(|m| {
                m.kind == MessageKind::Reply
                    && m.at >= b.at
                    && m.at <= said.at
                    && (m.text.contains('?') || m.text.contains('？'))
            })
        };
        let before = before.filter(|b| b.via == said.via && !asked(b));
        let open = |d: &Dispatch| self.draft_open(d, &s, now);
        let Some(d) = draft_meant(recent, open, code, said, before.map(|m| m.id.as_str())) else { return Ok(None) };
        let l = self.k.language();
        let id = new_id("a");
        let text = match (d, go) {
            (None, _) => tr!(l, "没有编号 {} 的草稿。", "There is no draft {}.", code.unwrap_or_default()),
            (Some(d), _) if !self.draft_open(&d, &s, now) => self.draft_gone(&d, &s, l)?,
            (Some(d), true) => {
                let code = d.code.unwrap_or_default();
                match self.send_draft(&d, &DraftSend::default(), Some(id.clone())) {
                    Ok(run) => tr!(l, "已派出草稿 {code}：{}", "Draft {code} sent: {}", self.went_to(&d, &run, l)?),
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
            looked: vec![],
            pages: vec![],
        };
        let kept = self.k.db.add_reply(&said.id, &[], &m)?;
        self.steward_changed();
        Ok(kept.then_some(m))
    }
}
