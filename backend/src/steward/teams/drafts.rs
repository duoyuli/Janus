//! Drafts: the goal the steward writes for a team waits for the person's go, given in the app
//! or in their own words (「派3」), which Janus reads before the model wakes; sent, it goes as a goal
//! run of the team with the person's words as they were, or it is declined or runs out.

use super::*;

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
            (waiting.len() == 1 && before == Some(waiting[0].said.as_str())).then(|| waiting.pop())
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

/// The goal the team's lead reads: what the steward wrote, the person's words as Janus copied
/// them, and the background the steward added, each said for what it is.
pub(super) fn goal_text(d: &Dispatch, c: &Clock, l: Lang) -> String {
    let words = quoted(&d.words, d.via, d.said_at, c, l);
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

/// A draft the person dispatches (`POST /api/steward/dispatches/{id}/send`): the goal as they edited it,
/// none to send it as written.
#[derive(serde::Deserialize, Default)]
pub struct DraftSend {
    pub goal: Option<String>,
}

impl App {
    pub(super) fn dispatch(
        self: &Arc<Self>,
        wake: &Wake,
        s: &Settings,
        team: &str,
        goal: &str,
        context: &str,
        l: Lang,
    ) -> Result<String> {
        let _one = self.steward.dispatching.lock().unwrap();
        let said = answering(wake)?;
        let (team, _) = self.steward_team(s, team)?;
        if goal.is_empty() {
            bail!("goal 要写");
        }
        if goal.chars().count() > GOAL_MAX || context.chars().count() > CONTEXT_MAX {
            bail!("goal 最多 {GOAL_MAX} 字，context 最多 {CONTEXT_MAX} 字：只写用得上的");
        }
        if let Some(d) = self.db.dispatch_for(&said.id, &team.id)? {
            return Ok(tr!(
                l,
                "这条消息已经交给过这个团队了。{}",
                "This message went to this team already. {}",
                self.dispatch_line(&d, &team, l)?
            ));
        }
        // One past those of the drafts written within a draft's life, sent or not: a number the
        // person read is not another draft's while it could still be sent.
        let top = self.db.dispatches(now_ms() - DRAFT_LIFE)?.iter().filter_map(|d| d.code).max();
        let code = top.unwrap_or(0) + 1;
        let d = Dispatch {
            id: new_id("d"),
            said: said.id.clone(),
            via: said.via,
            said_at: said.at,
            words: said.text.clone(),
            team: team.id.clone(),
            goal: goal.to_string(),
            context: context.to_string(),
            state: DispatchState::Draft,
            code: Some(code),
            run: None,
            created_at: now_ms(),
            decided_at: None,
        };
        self.db.put_dispatch(&d)?;
        let drafted = DraftedLog { dispatch: d.id.clone(), team: team.name.clone(), goal: goal_title(goal), code };
        log(self, wake, ActivityData::Drafted(drafted))?;
        self.steward_changed();
        self.dispatch_line(&d, &team, l)
    }

    /// Put the goal of `d` on its team's queue, with the pictures of the person's message `said`
    /// (none once the conversation was cleared); the run's id.
    pub(super) fn enqueue_dispatch(&self, d: &Dispatch, said: Option<&Message>) -> Result<String> {
        let key = format!("steward:{}", d.said);
        if self.db.dispatched(&d.team, &key)?.is_some() {
            bail!("这条消息已经交给过这个团队了");
        }
        let images = said.map(|m| self.steward_images_of(m)).unwrap_or_default();
        let text = goal_text(d, &self.clock(), self.language());
        self.enqueue_now(&d.team, &text, &images, Origin::Steward { key })
    }

    /// What became of `d`, for the model to tell the person.
    pub(super) fn dispatch_line(&self, d: &Dispatch, team: &Team, l: Lang) -> Result<String> {
        let name = &team.name;
        Ok(match (d.state, &d.run, d.code) {
            (DispatchState::Dispatched, Some(run), _) => {
                let state = self.db.record(run)?.map(|r| state_line(&r, l)).unwrap_or_default();
                let back = match d.via {
                    Via::Wechat => tr!(l, "对话和微信", "the conversation and WeChat"),
                    Via::App => tr!(l, "对话", "the conversation"),
                };
                tr!(
                    l,
                    "已交给「{name}」团队（任务 {run}），{state}。团队提问、交付或失败时，Janus 会写进{back}，不用你再告诉用户怎么跟进。",
                    "Passed to the {name} team (run {run}), {state}. When the team asks, delivers or fails, Janus writes it into {back}; no need to tell the person how to follow it."
                )
            }
            (DispatchState::Draft, _, Some(code)) => tr!(
                l,
                "已起草给「{name}」团队的目标（草稿 {code}），用户确认才派出。告诉用户：在应用里点「派出」，或回复「派{code}」；不要说已经派出。这条回答里不要提问（包括问要不要派）：回答里有问号时，用户只回「好」不算派出，要回「派{code}」。",
                "A goal for the {name} team is drafted (draft {code}); it goes once the person says so. Tell the person: press Send in the app, or reply \"send {code}\"; do not say it went. Ask nothing in this answer (not even whether to send it): when the answer has a question mark, a bare \"ok\" does not send it, \"send {code}\" does."
            ),
            _ => tr!(l, "用户说过这件事不交给「{name}」团队。", "The person said this does not go to the {name} team."),
        })
    }

    /// Whether draft `d` may still go: not decided, not too old, its team still allowed.
    pub(super) fn draft_open(&self, d: &Dispatch, s: &Settings, now: i64) -> bool {
        d.state == DispatchState::Draft
            && now - d.created_at < DRAFT_LIFE
            && s.team(&d.team) != TeamAccess::Off
            && self.team(&d.team).is_ok()
    }

    /// Where draft `d` went as run `run`, and how that stands: 「交给「X」团队（任务 r），排队中。」.
    pub(super) fn passed_to(&self, d: &Dispatch, run: &str, l: Lang) -> Result<String> {
        let team = self.team(&d.team).map(|team| team.name).unwrap_or_default();
        let state = match self.db.record(run)? {
            Some(r) => state_line(&r, l),
            None => tr!(l, "任务已经删了", "the run was deleted"),
        };
        Ok(tr!(l, "交给「{team}」团队（任务 {run}），{state}。", "to the {team} team (run {run}), {state}."))
    }

    /// Why draft `d`, which the person named, no longer waits: sent (where to), not sent, its
    /// team no longer open, or too old.
    pub(super) fn draft_gone(&self, d: &Dispatch, s: &Settings, l: Lang) -> Result<String> {
        let code = d.code.unwrap_or_default();
        Ok(match (d.state, &d.run) {
            (DispatchState::Dispatched, Some(run)) => {
                tr!(l, "草稿 {code} 已经派出了：{}", "Draft {code} went already: {}", self.passed_to(d, run, l)?)
            }
            (DispatchState::Declined, _) => tr!(l, "草稿 {code} 已经不派了。", "Draft {code} was dropped."),
            _ if s.team(&d.team) == TeamAccess::Off || self.team(&d.team).is_err() => tr!(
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
        Ok(self.db.drafts()?.into_iter().filter(|d| self.draft_open(d, s, now)).collect())
    }

    /// Send draft `d` (with the goal the person edited, if any), logged under message `by`; the
    /// run's id.
    pub(super) fn send_draft(&self, d: &Dispatch, goal: Option<&str>, by: Option<String>) -> Result<String> {
        let _one = self.steward.dispatching.lock().unwrap();
        let s = self.steward_settings()?;
        if !self.steward_ready(&s) {
            bail!("管家的同意已经撤回");
        }
        // As it is now, not as the caller read it: declined meanwhile, it does not go.
        let mut d = self.db.dispatch(&d.id)?.context("没有这个草稿")?;
        if !self.draft_open(&d, &s, now_ms()) {
            bail!("这个草稿已经过期或处理过了");
        }
        if let Some(g) = goal.map(str::trim).filter(|g| !g.is_empty()) {
            if g.chars().count() > GOAL_MAX {
                bail!("目标最多 {GOAL_MAX} 字");
            }
            d.goal = g.to_string();
        }
        let said = self.db.message(&d.said)?;
        let run = self.enqueue_dispatch(&d, said.as_ref())?;
        if !self.db.decide_draft(&d.id, Some(&run), &d.goal, now_ms())? {
            bail!("这个草稿已经处理过了");
        }
        let team = self.team(&d.team).map(|team| team.name).unwrap_or_default();
        let goal = goal_title(&d.goal);
        let dispatched = DispatchedLog { from: DispatchedFrom::Dispatch(d.id), run: run.clone(), team, goal };
        log_by(self, ActivityData::Dispatched(dispatched), by)?;
        Ok(run)
    }

    /// The person sends draft `id` from the app (`goal`: the goal as they edited it). A line of
    /// Janus's in the conversation says so, as it does for 「派N」, so the agent, which reads the
    /// conversation, does not take the draft for one still waiting.
    pub fn send_steward_draft(&self, id: &str, ask: DraftSend) -> Result<Value> {
        let d = self.db.dispatch(id)?.context("没有这个草稿")?;
        let note = new_id("a");
        let run = self.send_draft(&d, ask.goal.as_deref(), Some(note.clone()))?;
        let l = self.language();
        let code = d.code.unwrap_or_default();
        let m = Message {
            id: note,
            kind: MessageKind::Reply,
            text: tr!(
                l,
                "草稿 {code} 已在应用里派出：{}",
                "Draft {code} was sent from the app: {}",
                self.passed_to(&d, &run, l)?
            ),
            at: now_ms(),
            via: Via::App,
            images: vec![],
            looked: vec![],
        };
        // The draft went whatever becomes of the line: its run is there.
        if let Err(e) = self.db.add_message(&m) {
            crate::base::config::log(format!("派出草稿的消息没有存下：{e:#}"));
        }
        self.steward_changed();
        Ok(json!({ "run": run }))
    }

    /// The person does not want draft `id` sent.
    pub fn decline_steward_draft(&self, id: &str) -> Result<Value> {
        let d = self.db.dispatch(id)?.context("没有这个草稿")?;
        if !self.decline_draft(&d)? {
            bail!("这个草稿已经处理过了");
        }
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Draft `d` does not go: whether it was still waiting.
    pub(super) fn decline_draft(&self, d: &Dispatch) -> Result<bool> {
        let _one = self.steward.dispatching.lock().unwrap();
        self.db.decide_draft(&d.id, None, &d.goal, now_ms())
    }

    /// When the person's message `said` sends a draft or says not to (「派3」, 「不派3」; a bare
    /// 「好」 only for the one draft written for their message before), do it and answer without
    /// the model, unless the message is gone or the caller no longer wants it (`still`). None when
    /// the message says nothing to the drafts.
    pub(in crate::steward) fn answer_draft_words(
        &self,
        said: &Message,
        still: impl Fn() -> bool,
    ) -> Result<Option<Message>> {
        let Some((go, code)) = draft_words(&said.text).filter(|_| said.images.is_empty()) else { return Ok(None) };
        // Under `doing`'s lock, as clearing the conversation is: the message is there from this
        // check until its answer is kept.
        let _doing = self.steward.doing.lock().unwrap();
        if !(self.db.has_message(&said.id)? && still()) {
            return Ok(None);
        }
        let s = self.steward_settings()?;
        let now = now_ms();
        let recent = self.db.dispatches(now - DISPATCHED_DAYS * DAY)?;
        let earlier = self.db.messages(said.at - DRAFT_LIFE)?;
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
        let l = self.language();
        let id = new_id("a");
        let text = match (d, go) {
            (None, _) => tr!(l, "没有编号 {} 的草稿。", "There is no draft {}.", code.unwrap_or_default()),
            (Some(d), _) if !self.draft_open(&d, &s, now) => self.draft_gone(&d, &s, l)?,
            (Some(d), true) => {
                let code = d.code.unwrap_or_default();
                match self.send_draft(&d, None, Some(id.clone())) {
                    Ok(run) => tr!(l, "已派出草稿 {code}：{}", "Draft {code} sent: {}", self.passed_to(&d, &run, l)?),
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
        let m = Message { id, kind: MessageKind::Reply, text, at, via: said.via, images: vec![], looked: vec![] };
        let kept = self.db.add_reply(&said.id, &[], &m)?;
        self.steward_changed();
        Ok(kept.then_some(m))
    }
}
