//! Follow-ups: what the person has to follow up (a promise, someone waiting, a deadline), noted by
//! the steward, with the team it is for when it recognizes one, or by Janus (`FollowUpSource`).
//! The person marks one done, takes it back (not one to follow up), deletes it, or passes it on in
//! one step: the goal is shown to them first, written by Janus from the follow-up, and goes as a
//! goal run of a team (`Origin::Steward`), or as the first message of a chat with a digital
//! employee or an Agent, which the steward started as it does a draft's (again only once that run
//! or chat stopped, failed or was deleted); the follow-up then shows how it stands. What the person
//! settled stays settled: it is not noted again, reminded of or brought up in a brief.

use crate::app::App;
use crate::steward::agent::work::Wake;
use crate::steward::store::activity::{
    ActivityData, DispatchedFrom, DispatchedLog, FollowUpChangedLog, FollowUpClosedLog, FollowUpLog, FollowUpWas,
    PassedTo,
};
use crate::steward::store::teams::StewardTeamsDb;
use crate::steward::store::teams::{Asked, Dispatch, DispatchState, DispatchTarget, DispatchTo};
use crate::steward::store::wechat::WechatDb;
use crate::steward::store::wiki::WikiDb;
use crate::steward::store::wiki::{FollowUp, FollowUpState, NotedBy, Sent, Standing};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::records::RecordsDb;
use janus_model::chat::ChatWho;
use janus_model::record::goal_title;
use janus_model::record::status::RecordStatus;
use janus_model::run::origin::Origin;
use serde_json::{Value, json};
use std::sync::Arc;

/// How late a follow-up's due time may have come and still be told the person of: one long past
/// (noted late, or while Janus was off) is not.
const DUE_LATE_MS: i64 = 24 * 3600 * 1000;

/// The `why` a tool must give for changing or closing a follow-up.
fn why(args: &Value) -> Result<String> {
    let why = args["why"].as_str().map(str::trim).unwrap_or_default();
    if why.is_empty() {
        bail!("why 要写：依据是哪条信息");
    }
    Ok(janus_base::text::clip(why, 200))
}

/// Why a follow-up out with a team or a chat can be neither taken back nor changed back.
const OUT: &str = "这条跟进已经交出去了：先停止那个任务，或删掉那个对话";

/// The longest follow-up, and the longest goal the person may send.
pub(super) const TEXT_MAX: usize = 300;
pub(super) const GOAL_MAX: usize = 2000;
const DAY_MS: i64 = 24 * 3600 * 1000;
/// How long follow-ups no longer open stay on the follow-ups page and in the steward's prompt, and
/// how long one done or closed keeps the same words from being noted again. Those the person took
/// back or deleted keep them from it for good.
const SETTLED_MS: i64 = 30 * DAY_MS;
/// The most settled follow-ups the steward's prompt lists.
const SETTLED_TOLD: usize = 40;

/// A follow-up marked done, taken back or opened again by the person
/// (`PUT /api/steward/follow-ups/{id}`): `state` is `done`, `dismissed` or `open`.
#[derive(serde::Deserialize)]
pub struct FollowUpMark {
    pub state: FollowUpState,
}

/// What a follow-up no longer open was, in words: for the page and the steward's prompt.
fn settled_words(f: &FollowUp, l: Lang) -> String {
    match f.state() {
        FollowUpState::Open => String::new(),
        FollowUpState::Done => tr!(l, "用户已完成", "done by the person"),
        FollowUpState::Dismissed => tr!(l, "用户撤销了，不算跟进", "taken back by the person: not one to follow up"),
        FollowUpState::Closed => tr!(l, "你关掉了", "closed by you"),
        FollowUpState::Deleted => tr!(l, "用户删掉了", "deleted by the person"),
    }
}

/// Who a follow-up the person passes on goes to (`to`): a team, as a goal run; or a digital
/// employee or an Agent, as a chat with it in folder `project` (empty for a directory of its own).
#[derive(serde::Deserialize)]
#[serde(tag = "to", rename_all = "lowercase")]
pub enum FollowUpTo {
    Team {
        team: String,
    },
    Employee {
        employee: String,
        #[serde(default)]
        project: String,
    },
    Agent {
        agent: String,
        #[serde(default)]
        project: String,
    },
}

/// A follow-up the person passes on with `goal`, the one they were shown, maybe edited
/// (`POST /api/steward/follow-ups/{id}/send`).
#[derive(serde::Deserialize)]
pub struct FollowUpSend {
    #[serde(flatten)]
    pub to: FollowUpTo,
    pub goal: String,
}

impl App {
    /// The `add_follow_up` tool: `text`, `due` (Janus's time zone), the `team` it is for (a team
    /// the person lets the steward see) and the wiki `page` it is about, both optional.
    // @project-doc docs/domains/20261206-steward_teams.md#follow_ups
    pub(super) fn add_follow_up(&self, args: &Value, wake: &Wake, l: Lang) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let text = s("text");
        if text.is_empty() {
            bail!("text 要写");
        }
        let due = match s("due").as_str() {
            "" => None,
            raw => Some(crate::steward::agent::tools::due_ms(raw, &self.k.time_zone())?),
        };
        let team = match s("team").as_str() {
            "" => None,
            name => {
                let team = self
                    .library
                    .teams()?
                    .into_iter()
                    .find(|team| team.id == name || team.name == name)
                    .context("没有这个团队：只能写用户已有的团队，认不出就不写")?;
                Some(team.id)
            }
        };
        // The page by its title, when there is one by that name.
        let page = Some(s("page"))
            .filter(|p| !p.is_empty())
            .map(|p| self.wiki().resolve(&p).map(|n| crate::steward::wiki::store::title(&n).to_string()).unwrap_or(p));
        let f = FollowUp {
            id: new_id("t"),
            text: janus_base::text::clip(&text, TEXT_MAX),
            due,
            standing: Standing::Open,
            created_at: now_ms(),
            by: NotedBy::Steward,
            team,
            page,
            sent: None,
        };
        self.note_follow_up(&f)?;
        crate::steward::agent::tools::log(
            self,
            wake,
            ActivityData::FollowUp(FollowUpLog { follow_up: f.id, text: f.text }),
        )?;
        Ok(tr!(
            l,
            "已记进跟进：用户能看到，可以一键交给团队、数字员工或 Agent，也能撤回。",
            "Noted as a follow-up: the person sees it, may pass it to a team, a digital employee or an Agent in one step, or take it back."
        ))
    }

    /// Keep follow-up `f`, newly noted, by the steward or by Janus, unless it repeats one: the
    /// same words (letters and digits, any case) as one still open are not noted again, nor as one
    /// the person took back or deleted, or one done or closed lately; nor a second from the same
    /// consolidation (whether it was kept). Nothing of the steward's settings is read, so one is
    /// kept with the steward off too.
    pub(crate) fn note_follow_up(&self, f: &FollowUp) -> Result<bool> {
        let same = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        if let Some(was) = self
            .k
            .db
            .follow_ups_not_to_repeat(now_ms() - SETTLED_MS)?
            .into_iter()
            .find(|w| same(&w.text) == same(&f.text))
        {
            match was.state() {
                FollowUpState::Open => bail!("已经记着这一条了：「{}」，不用再记", was.text),
                FollowUpState::Dismissed | FollowUpState::Deleted => {
                    bail!("用户撤销或删掉过这一条：「{}」，不是要跟进的事，不要再记", was.text)
                }
                FollowUpState::Done | FollowUpState::Closed => bail!("这一条已经处理完了：「{}」，不要再记", was.text),
            }
        }
        self.k.db.add_follow_up(f)
    }

    /// The open follow-up a tool names (`id`: its id, or its words as listed), one the steward
    /// may still change: not done, not out with a team or a chat.
    fn open_follow_up(&self, args: &Value) -> Result<FollowUp> {
        let id = args["id"].as_str().map(str::trim).unwrap_or_default();
        if id.is_empty() {
            bail!("id 要写：跟进列表里的 id");
        }
        let f = match self.k.db.follow_up(id)? {
            Some(f) => f,
            None => self
                .k
                .db
                .follow_ups(now_ms())?
                .into_iter()
                .find(|f| f.is_open() && f.text == id)
                .context("没有这条跟进：id 要写跟进列表里的 id")?,
        };
        if !f.is_open() {
            bail!("这条跟进已经关掉了，用户处理过的不要再动");
        }
        if self.follow_up_out(&f)? {
            bail!("这条跟进已经交给团队或对话了，由那边跟进，不用改");
        }
        Ok(f)
    }

    /// The `update_follow_up` tool: new words and/or due time (`none` takes it away) for an open
    /// follow-up, with `why`. Logged with what it was, so it can be put back.
    pub(super) fn update_follow_up(&self, args: &Value, wake: &Wake, l: Lang) -> Result<String> {
        let mut f = self.open_follow_up(args)?;
        let why = why(args)?;
        let was = FollowUpWas { text: f.text.clone(), due: f.due };
        if let Some(text) = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
            f.text = janus_base::text::clip(text, TEXT_MAX);
        }
        match args["due"].as_str().map(str::trim) {
            None | Some("") => {}
            Some("none") => f.due = None,
            Some(raw) => f.due = Some(crate::steward::agent::tools::due_ms(raw, &self.k.time_zone())?),
        }
        if was.text == f.text && was.due == f.due {
            bail!("text 和 due 都没变：要改就给出新的");
        }
        if !self.k.db.reword_follow_up(&f.id, (&f.text, f.due), (&was.text, was.due))? {
            bail!("这条跟进刚被用户处理或改过，重新看一遍再说");
        }
        crate::steward::agent::tools::log(
            self,
            wake,
            ActivityData::FollowUpChanged(FollowUpChangedLog { follow_up: f.id, text: f.text, due: f.due, was, why }),
        )?;
        Ok(tr!(
            l,
            "已改好这条跟进，用户能看到，也能撤销。",
            "The follow-up is changed; the person sees it and may undo it."
        ))
    }

    /// The `close_follow_up` tool: an open follow-up closed with `why`, for what the steward learned
    /// settled it. Logged; undoing it opens the follow-up again.
    pub(super) fn close_follow_up(&self, args: &Value, wake: &Wake, l: Lang) -> Result<String> {
        let f = self.open_follow_up(args)?;
        let why = why(args)?;
        self.settle_follow_up(&f, Standing::Closed { at: now_ms(), why: why.clone() })?;
        crate::steward::agent::tools::log(
            self,
            wake,
            ActivityData::FollowUpClosed(FollowUpClosedLog { follow_up: f.id, text: f.text, why }),
        )?;
        Ok(tr!(
            l,
            "已关掉这条跟进，用户能看到原因，也能撤销。",
            "The follow-up is closed; the person sees why and may undo it."
        ))
    }

    /// Put follow-up `f` in `to`, while it still stands as it was read: one the person or the
    /// steward settled meanwhile is not settled over. Every change of where a follow-up stands
    /// goes through here.
    fn settle_follow_up(&self, f: &FollowUp, to: Standing) -> Result<()> {
        if !self.k.db.settle_follow_up(&f.id, f.state(), &to)? {
            bail!("这条跟进刚被处理过，重新看一遍再说");
        }
        Ok(())
    }

    /// Undo what the steward did to follow-up `id`: put back its words and due time (`was`, while
    /// they are still as `now` left them), or open it again while it is still closed.
    pub(super) fn undo_follow_up(&self, id: &str, did: &ActivityData) -> Result<()> {
        let f = self.k.db.follow_up(id)?.context("这条跟进已经删了")?;
        match did {
            ActivityData::FollowUpChanged(c) => {
                if !self.k.db.reword_follow_up(id, (&c.was.text, c.was.due), (&c.text, c.due))? {
                    bail!("这条跟进之后又改过");
                }
                Ok(())
            }
            ActivityData::FollowUpClosed(_) if f.state() == FollowUpState::Closed => {
                self.settle_follow_up(&f, Standing::Open)
            }
            ActivityData::FollowUpClosed(_) => bail!("这条跟进已经重新打开或被你处理了"),
            _ => bail!("这一步没有可以撤销的"),
        }
    }

    /// Undo the steward's noting follow-up `id`: the person takes it back, as from the
    /// follow-ups page, so it is not noted again.
    pub(super) fn take_back_follow_up(&self, id: &str) -> Result<()> {
        let f = self.k.db.follow_up(id)?.context("这条跟进已经删了")?;
        self.settle_follow_up(&f, Standing::Dismissed { at: now_ms() })
    }

    /// Why undoing the steward's noting follow-up `id` cannot be done now; none when it can.
    pub(super) fn take_back_blocked(&self, id: &str) -> Result<Option<String>> {
        Ok(match self.k.db.follow_up(id)? {
            None => Some("这条跟进已经删了".into()),
            Some(f) if f.state() == FollowUpState::Deleted => Some("这条跟进已经删了".into()),
            Some(f) if f.state() == FollowUpState::Dismissed => Some("这条跟进已经撤销了".into()),
            Some(f) if self.follow_up_out(&f)? => Some(OUT.into()),
            Some(_) => None,
        })
    }

    /// Why what the steward did to follow-up `id` (`did`) cannot be undone now; none when it can.
    /// A change is undone while the follow-up is as the change left it; a close while it is still
    /// closed by it. Neither once the follow-up is out with a team or a chat.
    pub(super) fn follow_up_undo_blocked(&self, id: &str, did: &ActivityData) -> Result<Option<String>> {
        let Some(f) = self.k.db.follow_up(id)?.filter(|f| f.state() != FollowUpState::Deleted) else {
            return Ok(Some("这条跟进已经删了".into()));
        };
        if self.follow_up_out(&f)? {
            return Ok(Some(OUT.into()));
        }
        Ok(match did {
            ActivityData::FollowUpChanged(_) if !f.is_open() => Some("这条跟进已经关掉了".into()),
            ActivityData::FollowUpChanged(c) if c.text != f.text || c.due != f.due => Some("这条跟进之后又改过".into()),
            ActivityData::FollowUpClosed(_) if f.state() != FollowUpState::Closed => {
                Some("这条跟进已经重新打开或被你处理了".into())
            }
            _ => None,
        })
    }

    /// The follow-ups for a wake's system prompt: the open ones, each with its id, so the steward
    /// can change or close it as what it reads says, and does not note it again; then those settled
    /// lately, so it neither notes them again nor brings them up.
    pub(super) fn follow_ups_text(&self, l: Lang) -> Result<String> {
        let mut text = self.open_follow_ups_text(l)?;
        let settled: Vec<String> = self
            .k
            .db
            .closed_follow_ups(now_ms() - SETTLED_MS)?
            .iter()
            .take(SETTLED_TOLD)
            .map(|f| format!("- {}（{}）", f.text, settled_words(f, l)))
            .collect();
        if !settled.is_empty() {
            text.push_str(&tr!(
                l,
                "\n\n最近处理过的跟进（用户完成、撤销或删掉的，和你关掉的）：已经了结，不要再记成跟进，不要再提醒，回答和简报里也不要再当成待办提起；撤销和删掉的说明那不是要跟进的事，同一件事换个说法也不要再记：\n{}",
                "\n\nFollow-ups settled lately (done, taken back or deleted by the person, or closed by you): they are over; do not note them again, remind of them, or bring them up as to-dos in answers and briefs. One taken back or deleted was not one to follow up: do not note the same thing in other words either:\n{}",
                settled.join("\n")
            ));
        }
        Ok(text)
    }

    /// The follow-ups still open, for a wake's system prompt.
    fn open_follow_ups_text(&self, l: Lang) -> Result<String> {
        let c = self.k.clock();
        let teams = self.library.teams()?;
        let open: Vec<String> = self
            .k
            .db
            .follow_ups(now_ms())?
            .iter()
            .filter(|f| f.is_open())
            .map(|f| {
                let mut line = format!(
                    "- {}：{}（{}",
                    f.id,
                    f.text,
                    tr!(l, "记于 {}", "noted {}", c.format(f.created_at, "%Y-%m-%d"))
                );
                if let Some(due) = f.due {
                    line.push_str(&tr!(l, "，截止 {}", ", due {}", c.format(due, "%Y-%m-%d %H:%M")));
                }
                if let Some(team) = f.team.as_deref().and_then(|t| teams.iter().find(|team| team.id == t)) {
                    line.push_str(&tr!(l, "，{} 团队的事", ", the {} team's", team.name));
                }
                if let NotedBy::Consolidation { .. } = f.by {
                    line.push_str(&tr!(
                        l,
                        "，Janus 整理团队记忆时记下的",
                        ", noted by Janus consolidating a team's memory"
                    ));
                }
                if self.follow_up_out(f).unwrap_or(false) {
                    line.push_str(&tr!(l, "，已交出去", ", passed on"));
                }
                line.push_str(&tr!(l, "）", ")"));
                line
            })
            .collect();
        if open.is_empty() {
            return Ok(tr!(l, "\n\n还开着的跟进：没有。", "\n\nOpen follow-ups: none."));
        }
        Ok(tr!(
            l,
            "\n\n还开着的跟进（不要重复记；新信息表明哪条做完了、不再需要或被取代，用 close_follow_up 关掉；内容或时间变了用 update_follow_up 改；已交出去的不用管）：\n{}",
            "\n\nOpen follow-ups (do not note them again; when new information shows one is done, no longer needed or overtaken, close it with close_follow_up; when what it is or when it is due changed, change it with update_follow_up; leave the ones passed on):\n{}",
            open.join("\n")
        ))
    }

    /// Tell the person of each open follow-up whose due time came (within the last day, and after
    /// it was noted), once for that due time: a line of Janus's in the conversation, without the
    /// model, and to WeChat while it is connected.
    pub(super) fn remind_due_follow_ups(&self) -> Result<()> {
        let now = now_ms();
        let (c, l) = (self.k.clock(), self.k.language());
        let wechat =
            self.k.db.wechat_link()?.is_some().then_some(crate::steward::store::wechat::WechatDelivery::Pending);
        let mut told = false;
        for f in self.k.db.follow_ups_due(now, now - DUE_LATE_MS)? {
            let Some(due) = f.due.filter(|d| *d > f.created_at) else { continue };
            let m = crate::steward::store::Message {
                id: new_id("d"),
                kind: crate::steward::store::MessageKind::Due,
                text: tr!(
                    l,
                    "跟进到时间了：{}（截止 {}）",
                    "A follow-up is due: {} (due {})",
                    f.text,
                    c.format(due, "%Y-%m-%d %H:%M")
                ),
                at: now,
                via: crate::steward::store::Via::App,
                images: vec![],
                looked: vec![],
                pages: vec![],
            };
            told |= self.k.db.add_due_note(&m, &f.id, due, wechat)?;
        }
        if told {
            if wechat.is_some() {
                self.queue_wechat_waiting()?;
            }
            self.steward_changed();
        }
        Ok(())
    }

    /// The teams the steward may name in a follow-up, for its prompt: a line each.
    pub(super) fn follow_up_teams(&self, l: Lang) -> Result<String> {
        let teams = self.library.teams()?;
        if teams.is_empty() {
            return Ok(String::new());
        }
        let lines: Vec<String> = teams
            .iter()
            .map(|team| {
                let shared_context = janus_base::text::one_line(team.shared_context.trim(), 80);
                if shared_context.is_empty() {
                    format!("- {}", team.name)
                } else {
                    format!("- {}：{shared_context}", team.name)
                }
            })
            .collect();
        Ok(tr!(
            l,
            "\n\n用户的团队（跟进是哪个团队的事，就在 add_follow_up 的 team 里写它的名字）：\n{}",
            "\n\nThe person's teams (when a follow-up is one team's business, name it in add_follow_up's `team`):\n{}",
            lines.join("\n")
        ))
    }

    /// The person marks follow-up `id` done, takes it back (not one to follow up) or opens it
    /// again; with none, deletes it. A deleted one is kept, out of every list, so the steward does
    /// not note it again.
    pub fn mark_follow_up(&self, id: &str, state: Option<FollowUpState>) -> Result<Value> {
        let f = self.k.db.follow_up(id)?.filter(|f| f.state() != FollowUpState::Deleted).context("没有这条跟进")?;
        let to = Standing::by_person(state.unwrap_or(FollowUpState::Deleted), now_ms())
            .context("state 只能是 open、done 或 dismissed")?;
        self.settle_follow_up(&f, to)?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person passes follow-up `id` on with `goal` (the one they were shown, maybe edited):
    /// to a team as a goal run, or to a digital employee or an Agent as a chat; once while that run
    /// or chat is there. Under the lock every handoff of the steward's takes, from the checks to
    /// the activity row, so two clicks at once send it once.
    pub fn send_follow_up(self: &Arc<Self>, id: &str, ask: FollowUpSend) -> Result<Value> {
        let _one = self.steward.dispatching.lock().unwrap();
        let f = self.k.db.follow_up(id)?.filter(|f| f.state() != FollowUpState::Deleted).context("没有这条跟进")?;
        if !f.is_open() {
            bail!("这条跟进已经处理过了");
        }
        if self.follow_up_out(&f)? {
            bail!("这条跟进已经交出去了");
        }
        let goal = ask.goal.trim();
        if goal.is_empty() {
            bail!("目标是空的");
        }
        if goal.chars().count() > GOAL_MAX {
            bail!("目标最多 {GOAL_MAX} 字");
        }
        let (run, to) = match ask.to {
            FollowUpTo::Team { team } => self.follow_up_to_team(&f, &team, goal)?,
            FollowUpTo::Employee { employee, project } => {
                let e = self.library.employee(&employee).context("没有这名数字员工")?;
                if e.agent.is_empty() {
                    bail!("数字员工「{}」还没有绑定 Agent", e.name);
                }
                self.follow_up_to_chat(&f, &project, ChatWho::Employee(e.id), goal)?
            }
            FollowUpTo::Agent { agent, project } => {
                let a = self.agents.agent(&agent).context("没有这个 Agent")?;
                self.follow_up_to_chat(&f, &project, ChatWho::Agent(a.id), goal)?
            }
        };
        let dispatched = DispatchedLog {
            from: DispatchedFrom::FollowUp(f.id.clone()),
            run: run.clone(),
            to,
            goal: goal_title(goal),
        };
        crate::steward::agent::tools::log_by(self, ActivityData::Dispatched(dispatched), None)?;
        self.steward_changed();
        Ok(json!({ "run": run }))
    }

    /// Queue follow-up `f`'s `goal` as a goal run of team `team`: its id and the team written into
    /// the follow-up in one write before it is queued, so it is out with that run or was sent
    /// already, and nothing is left to write once the run is there; a run that cannot be queued
    /// puts the follow-up back. Sent again after its run stopped or failed, under a key of its own.
    fn follow_up_to_team(&self, f: &FollowUp, team: &str, goal: &str) -> Result<(String, PassedTo)> {
        let team = self.library.team(team).context("没有这个团队")?;
        let was = f.sent.as_ref().map(|t| t.run.as_str());
        let key = match was {
            None => format!("follow-up:{}", f.id),
            Some(was) => format!("follow-up:{}:{was}", f.id),
        };
        if self.k.db.dispatched(&team.id, janus_model::record::status::RunOrigin::Steward, &key)?.is_some() {
            bail!("这条跟进已经派给这个团队了");
        }
        let sent = Sent { to: DispatchTarget::Team, run: new_id("r") };
        if !self.k.db.follow_up_sent(&f.id, (Some(&team.id), Some(&sent)), was)? {
            bail!("这条跟进已经交出去了");
        }
        if let Err(e) = self.ports.runs.enqueue_now(&sent.run, &team.id, goal, &[], Origin::Steward { key }) {
            let back = self.k.db.follow_up_sent(&f.id, (f.team.as_deref(), f.sent.as_ref()), Some(&sent.run));
            janus_base::config::logged(back, "follow-up not put back");
            return Err(e);
        }
        Ok((sent.run, PassedTo::Team { team: team.name }))
    }

    /// Start follow-up `f`'s `goal` as a chat with `with` in `project` (any folder of the
    /// person's; empty for a directory of its own), as the steward starts a draft's: the chat's id
    /// written into the follow-up, and the steward's dispatch for it kept, before it starts, so
    /// what it says is written back from its first turn; a chat that cannot start takes both back.
    fn follow_up_to_chat(
        self: &Arc<Self>,
        f: &FollowUp,
        project: &str,
        with: ChatWho,
        goal: &str,
    ) -> Result<(String, PassedTo)> {
        let project = match project.trim() {
            "" => String::new(),
            typed => self.library.existing_folder(typed)?.to_string_lossy().into_owned(),
        };
        let now = now_ms();
        let sent = Sent { to: DispatchTarget::Chat, run: new_id("r") };
        let d = Dispatch {
            id: new_id("d"),
            asked: Asked::FollowUp(f.id.clone()),
            to: DispatchTo::Chat { project, with },
            goal: goal.to_string(),
            context: String::new(),
            state: DispatchState::Dispatched,
            code: None,
            run: Some(sent.run.clone()),
            created_at: now,
            decided_at: Some(now),
            // The first message, the goal, is the steward's.
            chat_sends: 1,
        };
        let was = f.sent.as_ref().map(|t| t.run.as_str());
        if !self.k.db.follow_up_sent(&f.id, (f.team.as_deref(), Some(&sent)), was)? {
            bail!("这条跟进已经交出去了");
        }
        let started = self.k.db.put_dispatch(&d).and_then(|()| self.start_dispatch_chat(&d, &sent.run, None));
        if let Err(e) = started {
            janus_base::config::logged(self.k.db.drop_dispatch(&d.id), "follow-up's dispatch not dropped");
            let back = self.k.db.follow_up_sent(&f.id, (f.team.as_deref(), f.sent.as_ref()), Some(&sent.run));
            janus_base::config::logged(back, "follow-up not put back");
            return Err(e);
        }
        Ok((sent.run, self.passed(&d)))
    }

    /// Whether follow-up `f` is out with a team or a chat: its run or chat is there and did not
    /// stop or fail. One whose run or chat stopped, failed or was deleted can go again.
    pub(super) fn follow_up_out(&self, f: &FollowUp) -> Result<bool> {
        let Some(sent) = &f.sent else { return Ok(false) };
        Ok(self
            .k
            .db
            .record(&sent.run)?
            .is_some_and(|r| !matches!(r.status, RecordStatus::Cancelled | RecordStatus::Failed)))
    }

    /// The goal a follow-up would go with, for the person to read before it goes: what to do, by
    /// when, what the wiki says of what it is about, and where it came from.
    fn follow_up_goal(&self, f: &FollowUp, c: &Clock, l: Lang) -> String {
        let mut goal = f.text.clone();
        if let Some(due) = f.due {
            goal.push_str(&tr!(l, "\n\n截止：{}", "\n\nDue: {}", c.date_time(due, l)));
        }
        let store = self.wiki();
        let page = f
            .page
            .as_deref()
            .and_then(|p| store.resolve(p))
            .and_then(|n| store.read(&n).ok().flatten())
            .filter(|p| !p.parsed.private);
        if let Some(p) = page.filter(|p| !p.parsed.summary_text.is_empty()) {
            goal.push_str(&tr!(
                l,
                "\n\n背景（{}）：{}",
                "\n\nBackground ({}): {}",
                crate::steward::wiki::store::title(&p.name),
                janus_base::text::clip(&p.parsed.summary_text, 400)
            ));
        }
        if let NotedBy::Consolidation { detail, .. } = &f.by
            && !detail.is_empty()
        {
            goal.push_str("\n\n");
            goal.push_str(detail);
        }
        goal.push_str(&match f.by {
            NotedBy::Steward => tr!(
                l,
                "\n\n这件事是用户的管家从用户的信息里找出的跟进，用户确认后交来。拿不准的地方问用户。",
                "\n\nThe person's steward found this follow-up in their information; the person sent it. Ask the person when unsure."
            ),
            NotedBy::Consolidation { .. } => tr!(
                l,
                "\n\n这件事是 Janus 整理团队记忆时找出的跟进，用户确认后交来。拿不准的地方问用户。",
                "\n\nJanus found this follow-up consolidating a team's memory; the person sent it. Ask the person when unsure."
            ),
        });
        goal
    }

    /// The follow-ups: open ones and those settled in the last 30 days (none deleted), each with
    /// the team it is for, the goal it would go with, and the run or the chat it went to.
    pub(super) fn follow_up_rows(&self, c: &Clock, l: Lang) -> Result<Vec<Value>> {
        let now = c.now;
        let teams = self.library.teams()?;
        self.k
            .db
            .follow_ups(now - SETTLED_MS)?
            .iter()
            .map(|f| {
                let team = f.team.as_deref().and_then(|t| teams.iter().find(|team| team.id == t));
                let sent = match &f.sent {
                    Some(sent) => {
                        self.k.db.record(&sent.run)?.map(|row| self.sent_row(sent, &row, team, l)).transpose()?
                    }
                    None => None,
                };
                // How it was settled, worded: none while open.
                let closed = match &f.standing {
                    Standing::Open | Standing::Deleted { .. } => None,
                    Standing::Done { at } => Some(tr!(l, "完成于 {}", "Done {}", c.date_time(*at, l))),
                    Standing::Dismissed { .. } => Some(tr!(l, "撤销了：不算跟进", "Taken back: not one to follow up")),
                    Standing::Closed { why, .. } => Some(tr!(l, "管家关掉：{why}", "Closed by the steward: {why}")),
                };
                Ok(json!({
                    "id": f.id,
                    "text": f.text,
                    "state": f.state(),
                    "closed": closed,
                    "due": f.due.map(|d| c.date_time(d, l)),
                    "overdue": f.is_open() && f.due.is_some_and(|d| d < now),
                    "page": f.page,
                    // The team it is for, while it is there.
                    "team": team.map(|team| json!({ "id": team.id, "name": team.name })),
                    "source": f.by.source(),
                    // Who noted it, for one Janus did: the steward's need no word on its page.
                    "sourceLabel": match f.by {
                        NotedBy::Steward => None,
                        NotedBy::Consolidation { .. } => Some(tr!(l, "团队记忆整理", "Team memory consolidation")),
                    },
                    // Whom it is suggested to, for one Janus noted from a consolidation.
                    "suggest": self.suggested_for(&f.by, l),
                    "sent": sent,
                    // Open and not out: never sent, or its run or chat stopped, failed or was deleted.
                    "sendable": f.is_open() && !self.follow_up_out(f)?,
                    "goal": self.follow_up_goal(f, c, l),
                }))
            })
            .collect()
    }

    /// Where a follow-up went, while that run or chat (`row`) is there: whom (the team it is for,
    /// `team`, while there; the chat's from the steward's dispatch), how it stands now, and the
    /// run's or the chat's page to open.
    fn sent_row(
        &self,
        sent: &Sent,
        row: &janus_kernel::records::RecordRow,
        team: Option<&janus_library::team::Team>,
        l: Lang,
    ) -> Result<Value> {
        let to = match sent.to {
            DispatchTarget::Team => {
                let name =
                    team.map_or_else(|| janus_model::json::text(&row.snapshot["team"]["name"]), |t| t.name.clone());
                PassedTo::Team { team: name }
            }
            DispatchTarget::Chat => match self.k.db.dispatch_of_run(&sent.run)? {
                Some(d) => self.passed(&d),
                None => PassedTo::Chat { with: janus_session::row_title(row, l) },
            },
        };
        let chat = sent.to == DispatchTarget::Chat;
        Ok(json!({
            "to": to.words(l),
            "line": self.ports.records.row_label(row, l).text,
            "run": (!chat).then_some(&sent.run),
            "solo": chat.then_some(&sent.run),
            "open": match chat {
                false => tr!(l, "看任务", "View run"),
                true => tr!(l, "看对话", "View chat"),
            },
        }))
    }

    /// The follow-ups page and the conversation's way to it (the view's `followUps`): the line on
    /// the button, what the page is for, the open follow-ups, those settled in the last 30 days,
    /// the teams one can go to, and for a chat the folders offered and whom it is with unless the
    /// person picks another.
    pub(super) fn follow_ups_view(&self, c: &Clock, l: Lang) -> Result<Value> {
        let (open, settled): (Vec<Value>, Vec<Value>) =
            self.follow_up_rows(c, l)?.into_iter().partition(|f| f["state"] == FollowUpState::Open.as_str());
        let overdue = open.iter().filter(|f| f["overdue"] == true).count();
        let line = match (open.len(), overdue) {
            (0, _) => tr!(l, "没有要跟进的", "Nothing to follow up"),
            (n, 0) => tr!(l, "{n} 条要跟进", "{n} to follow up"),
            (n, k) => tr!(l, "{n} 条要跟进 · {k} 条过期", "{n} to follow up · {k} overdue"),
        };
        Ok(json!({
            "line": line,
            "overdue": overdue > 0,
            "note": tr!(
                l,
                "管家从你的信息里、Janus 从团队记忆的整理里找出的要跟进的事。做完了点「完成」；不是要跟进的事点「撤销」。处理过的不会再提醒，简报里也不再提，撤销和删掉的管家以后不会再记。",
                "What the steward found you have to follow up, and what Janus found consolidating team memory. Mark one Done once you did it; Take back one that is not a follow-up. Settled ones are not reminded of or brought up in briefs again, and the steward does not note those taken back or deleted again."
            ),
            "open": open,
            "settled": settled,
            "sendTo": self.follow_up_targets()?,
            "chat": self.follow_up_chat()?,
        }))
    }

    /// The follow-ups a brief lists as ready to go: open, not sent, with the team they are for.
    pub(super) fn sendable_follow_ups(&self, c: &Clock, l: Lang) -> Result<Vec<Value>> {
        Ok(self.follow_up_rows(c, l)?.into_iter().filter(|f| f["sendable"] == true && !f["team"].is_null()).collect())
    }

    /// The teams a follow-up can go to: every team, as the person sends it themselves.
    fn follow_up_targets(&self) -> Result<Vec<Value>> {
        Ok(self.library.teams()?.iter().map(|team| json!({ "id": team.id, "name": team.name })).collect())
    }

    /// What a follow-up's chat offers, as a draft's chat does: the folders (a new empty one, the
    /// projects the person chatted in and the folders of the teams open to the steward; any other
    /// the person picks), and whom it is with unless they pick another (the Agent of their last
    /// chat; none while no Agent can run).
    fn follow_up_chat(&self) -> Result<Value> {
        let l = self.k.language();
        let projects = self.steward_projects(&self.steward_settings()?)?;
        let with = match self.steward_chat_who("") {
            Ok(ChatWho::Agent(id)) => json!({ "agent": id }),
            Ok(ChatWho::Employee(id)) => json!({ "employee": id }),
            Err(_) => Value::Null,
        };
        Ok(json!({
            "projects": projects.iter().map(|(path, name)| json!({ "path": path, "name": name })).collect::<Vec<_>>(),
            "ownFolder": crate::steward::teams::folder_named(&projects, "", l),
            "with": with,
        }))
    }
}
