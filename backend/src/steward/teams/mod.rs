//! The steward and the person's teams. The person picks, for each team, whether the
//! steward may see its team and draft work for it (`TeamAccess`). Only the conversation's agent
//! reaches a team (`Job::may_use`), and what it writes is a draft that goes as a goal run of the
//! team (`Origin::Steward`, one per message and team) once the person says so: the go
//! is the app's button or the person's own words (「派3」), which Janus reads before the model
//! wakes; the model has no tool for it. The goal carries the person's words as they
//! were, copied by Janus, apart from what the steward wrote. On a run it dispatched, it may pass
//! the person's words to the lead, answer a question the person answered, or stop it.
// @project-doc docs/domains/20261206-steward_teams.md#teams

pub(in crate::steward) mod messages;

use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::text::{Clock, clip};
use crate::base::util::{new_id, now_ms};
use crate::engine::action::{ActionRequest, RecordAction, Refused, SessionAction, SessionTarget};
use crate::engine::record::RecordKind;
use crate::engine::record::events::EventKind;
use crate::engine::record::status::RecordStatus;
use crate::engine::session::InputAction;
use crate::engine::view::{goal_title, row_label, row_title};
use crate::steward::agent::tools::{log, log_by, tool};
use crate::steward::agent::work::Wake;
use crate::steward::store::activity::{
    ActivityData, AnsweredLog, DispatchedFrom, DispatchedLog, DraftedLog, RelayedLog, StoppedLog,
};
use crate::steward::store::teams::{Dispatch, DispatchState};
use crate::steward::store::wechat::WechatDelivery;
use crate::steward::store::{Message, MessageKind, Via};
use crate::steward::{Settings, TeamAccess};
use crate::store::db::{RecordRow, RecordsPage};
use crate::team::Team;
use crate::team::run::queue::Origin;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::sync::Arc;

const DAY: i64 = 24 * 3600 * 1000;
/// How long a draft waits for the person's go.
pub const DRAFT_LIFE: i64 = DAY;
/// How much of a team's shared context `list_teams` shows, and how many of its latest goals.
const SHARED_CONTEXT_MAX: usize = 600;
const RECENT_GOALS: usize = 5;
/// The longest goal and background the steward may write.
const GOAL_MAX: usize = 2000;
const CONTEXT_MAX: usize = 3000;
/// How far back the runs it dispatched are listed in its prompt and on its page.
const DISPATCHED_DAYS: i64 = 7;

/// The tools for the teams, as the model reads them.
pub(super) fn definitions(l: Lang) -> Vec<Value> {
    let run =
        json!({ "type": "string", "description": tr!(l, "任务的 id（r- 开头）", "The run's id (starts with r-)") });
    vec![
        tool(
            "list_teams",
            tr!(
                l,
                "列出用户允许你把事交给的团队：名字、目录、共享资料的开头、成员和职责、派出前要不要用户确认，以及最近的目标。",
                "List the teams the person lets you pass work to: name, folder, the start of their shared context, members and their duties, whether a goal waits for the person's go, and their latest goals."
            ),
            json!({}),
            &[],
        ),
        tool(
            "run_status",
            tr!(
                l,
                "看你派出的一个任务现在怎样：状态、在等用户处理的事、交付的结论。",
                "See where a run you dispatched stands: its state, what waits on the person, what it delivered."
            ),
            json!({ "run": run }),
            &["run"],
        ),
        tool(
            "dispatch",
            tr!(
                l,
                "把用户这条消息要做的事交给一个团队。goal 写要达成什么，第一行是标题；context 只写团队做这件事用得上、而它不知道的背景（可空）。用户的原话由 Janus 附上，不用抄。一条消息给一个团队只派一次；结果会说是已经派出，还是起草了等用户确认。",
                "Pass what the person asks in this message on to a team. `goal` says what is to be achieved, its first line the title; `context` only what the team needs for it and does not know (may be empty). Janus adds the person's own words; do not copy them. One message goes to a team once; the result says whether it went or is a draft waiting for the person's go."
            ),
            json!({
                "team": { "type": "string", "description": tr!(l, "团队的名字或 id", "The team's name or id") },
                "goal": { "type": "string" },
                "context": { "type": "string" },
            }),
            &["team", "goal"],
        ),
        tool(
            "tell_run",
            tr!(
                l,
                "把用户的话转给你派出的任务的负责人：补充要求、改主意、交付后还要改的。Janus 会附上用户的原话。",
                "Pass the person's words on to the lead of a run you dispatched: more to it, a change of mind, what to change after a delivery. Janus adds the person's own words."
            ),
            json!({ "run": run, "text": { "type": "string" } }),
            &["run", "text"],
        ),
        tool(
            "answer_run",
            tr!(
                l,
                "用户回复了对话里团队的 #N（提问、等你审批、等你输入）时，按用户的意思处理，不替用户做决定。choice 写用户选的那一项的字母（A、B……，#N 里列着）；批准必须选一项。answer 写选项之外用户要转达的话，没选选项时就是用户的回答；没有就空着。填写时 content 按字段名写要填的值；用户不想填时 decline 为 true。Janus 会附上用户的原话。",
                "When the person replied to a team's #N in the conversation (a question, an approval, a form), act on what they meant; never decide for them. `choice` is the letter of the option they picked (A, B, …, as #N lists them); an approval needs one. `answer` is what else they want passed on, or their answer when they picked no option; empty when there is nothing. For a form, `content` holds the values by field name; `decline` true when they will not fill it in. Janus adds the person's own words."
            ),
            json!({
                "n": { "type": "integer" },
                "choice": { "type": "string" },
                "answer": { "type": "string" },
                "content": { "type": "object" },
                "decline": { "type": "boolean" },
            }),
            &["n"],
        ),
        tool(
            "stop_run",
            tr!(
                l,
                "用户要停掉你派出、还没交付的任务时用。",
                "Stop a run you dispatched that has not delivered, when the person asks to."
            ),
            json!({ "run": run }),
            &["run"],
        ),
    ]
}

/// Whether `said` may be words to the drafts, which Janus answers, not the model: read in their
/// turn, after what came before them.
pub(super) fn to_drafts(said: &Message) -> bool {
    said.images.is_empty() && draft_words(&said.text).is_some()
}

/// What the person's words say to the drafts: send or not (`true` sends), the draft numbered, or
/// the only one; none when they say neither.
fn draft_words(text: &str) -> Option<(bool, Option<i64>)> {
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
fn draft_meant(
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
fn via_name(via: Via, l: Lang) -> String {
    match via {
        Via::Wechat => tr!(l, "微信", "WeChat"),
        Via::App => tr!(l, "Janus 应用", "the Janus app"),
    }
}

/// The person's words as a goal or a message to the team quotes them: where and when, as they were.
fn quoted(words: &str, via: Via, at: i64, c: &Clock, l: Lang) -> String {
    let words = if words.trim().is_empty() { tr!(l, "[只有图片]", "[pictures only]") } else { words.trim().into() };
    let (via, at) = (via_name(via, l), c.format(at, "%m-%d %H:%M"));
    tr!(l, "（{via}，{at}）「{words}」", "({via}, {at}) \"{words}\"")
}

/// The goal the team's lead reads: what the steward wrote, the person's words as Janus copied
/// them, and the background the steward added, each said for what it is.
fn goal_text(d: &Dispatch, c: &Clock, l: Lang) -> String {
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

/// A refusal of a run's action, as the steward reads it.
/// A draft the person dispatches (`POST /api/steward/dispatches/{id}/send`): the goal as they edited it,
/// none to send it as written.
#[derive(serde::Deserialize, Default)]
pub struct DraftSend {
    pub goal: Option<String>,
}

/// The person's message the wake answers.
fn answering(wake: &Wake) -> Result<&Message> {
    wake.said.as_ref().context("只有回答用户的消息时才能这样做")
}

fn refused(r: Refused) -> anyhow::Error {
    match r {
        Refused::NotFound => anyhow!("没有这个任务"),
        Refused::Conflict(why) => why,
        Refused::Invalid(e) => e,
    }
}

/// The person's reply to #N, as the steward passes it on (`answer_run`).
struct Reply {
    n: i64,
    /// The letter of the option they picked, or its words; empty when they picked none.
    choice: String,
    /// What else they said, or their answer when they picked no option.
    answer: String,
    /// A form's values, by field.
    content: Value,
    /// They will not fill the form in.
    decline: bool,
}

/// Which of `options` choice `c` names: its letter, or its words.
fn chosen(options: &[String], c: &str) -> Option<usize> {
    let c = c.trim().trim_end_matches(['.', '、', '。']).trim();
    let by_letter = c.chars().next().filter(|_| c.chars().count() == 1).map(|ch| ch.to_ascii_uppercase());
    if let Some(ch) = by_letter.filter(char::is_ascii_uppercase) {
        let i = (ch as u8 - b'A') as usize;
        return (i < options.len()).then_some(i);
    }
    let c = c.to_lowercase();
    let words: Vec<String> = options.iter().map(|o| o.to_lowercase()).collect();
    words.iter().position(|o| *o == c).or_else(|| words.iter().position(|o| o.starts_with(&c)))
}

/// The values a form is filled in with: every field it must have, given.
fn form_content(schema: &Value, content: &Value, n: i64, l: Lang) -> Result<Value> {
    let fields = || crate::steward::teams::messages::form_fields(schema, l).join("\n");
    let Some(given) = content.as_object() else {
        bail!("#{n} 是一张表：content 按字段名写要填的值，用户不想填时 decline 为 true。字段：\n{}", fields())
    };
    let missing: Vec<String> = crate::engine::view::texts(&schema["required"])
        .into_iter()
        .filter(|k| given.get(k).is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())))
        .collect();
    if !missing.is_empty() {
        bail!("#{n} 还缺必填的 {}：问用户要，不要替用户编。字段：\n{}", missing.join("、"), fields());
    }
    Ok(content.clone())
}

/// A run's state in words, with where it waits in the queue.
fn state_line(row: &RecordRow, l: Lang) -> String {
    row_label(row, l).text
}

impl App {
    /// Set what the steward may do with each team named in `teams` (team id to `off`,
    /// `ask` or `auto`) in `s`; whether anything changed. `off` drops the entry: a team not listed
    /// is off.
    pub(super) fn set_steward_teams(
        &self,
        s: &mut Settings,
        teams: &std::collections::BTreeMap<String, TeamAccess>,
    ) -> Result<()> {
        if teams.is_empty() {
            return Ok(());
        }
        let known: Vec<String> = self.teams()?.into_iter().map(|team| team.id).collect();
        for (id, &access) in teams {
            if access != TeamAccess::Off && !known.contains(id) {
                bail!("团队 {id} 不存在");
            }
            if s.team(id) == access {
                continue;
            }
            match access {
                // Its drafts do not go, nor come back if the team is turned on again.
                TeamAccess::Off => {
                    self.db.decline_drafts_of(id, now_ms())?;
                    s.teams.remove(id)
                }
                _ => s.teams.insert(id.clone(), access),
            };
        }
        Ok(())
    }

    /// The teams the steward may see, with what it may do there: teams that still exist.
    pub(super) fn steward_teams(&self, s: &Settings) -> Result<Vec<(Team, TeamAccess)>> {
        Ok(self
            .teams()?
            .into_iter()
            .filter_map(|team| {
                let a = s.team(&team.id);
                (a != TeamAccess::Off).then_some((team, a))
            })
            .collect())
    }

    /// A team by what the model calls it: its id or its name.
    fn steward_team(&self, s: &Settings, name: &str) -> Result<(Team, TeamAccess)> {
        let name = name.trim();
        self.steward_teams(s)?
            .into_iter()
            .find(|(team, _)| team.id == name || team.name == name)
            .context("没有这个团队：用 list_teams 看能交给哪些团队")
    }

    /// A run the steward dispatched, while its team is still one it may see: what it wrote for
    /// it, the team, the run's record.
    fn dispatched_run(&self, s: &Settings, run: &str) -> Result<(Dispatch, Team, RecordRow)> {
        let d = self.db.dispatch_of_run(run.trim())?.context("这不是你派出的任务")?;
        let (team, _) = self
            .steward_teams(s)?
            .into_iter()
            .find(|(team, _)| team.id == d.team)
            .context("用户不再让你管这个团队的事")?;
        let row = self.db.record(run.trim())?.context("这个任务已经删了")?;
        Ok((d, team, row))
    }

    /// Call team tool `name` for the wake answering the person.
    pub(super) async fn steward_team_tool(
        self: &Arc<Self>,
        wake: &mut Wake,
        name: &str,
        args: &Value,
        l: Lang,
    ) -> Result<String> {
        let s = |k: &str| args[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let settings = self.steward_settings()?;
        match name {
            "list_teams" => self.list_teams(&settings, l),
            "run_status" => {
                let (_, team, row) = self.dispatched_run(&settings, &s("run"))?;
                self.run_status(&team, &row, l)
            }
            "dispatch" => self.dispatch(wake, &settings, &s("team"), &s("goal"), &s("context"), l),
            "tell_run" => self.tell_run(wake, &settings, &s("run"), &s("text"), l).await,
            "answer_run" => {
                let reply = Reply {
                    n: args["n"].as_i64().context("n 要写 #N 的编号")?,
                    choice: s("choice"),
                    answer: s("answer"),
                    content: args["content"].clone(),
                    decline: args["decline"].as_bool().unwrap_or(false),
                };
                self.answer_run(wake, &settings, &reply, l).await
            }
            "stop_run" => {
                let (_, team, row) = self.dispatched_run(&settings, &s("run"))?;
                self.stop_dispatched(&row).await?;
                log(self, wake, ActivityData::Stopped(StoppedLog { run: row.id, team: team.name }))?;
                Ok(tr!(l, "已停止。", "Stopped."))
            }
            other => bail!("没有这个工具：{other}"),
        }
    }

    fn list_teams(&self, s: &Settings, l: Lang) -> Result<String> {
        let teams = self.steward_teams(s)?;
        if teams.is_empty() {
            return Ok(tr!(l, "用户还没有让你把事交给任何团队。", "The person lets you pass work to no team yet."));
        }
        let mut out = vec![];
        for (team, _) in &teams {
            let folder = std::path::Path::new(&team.path).file_name().map(|f| f.to_string_lossy().to_string());
            let members: Vec<String> = team
                .members
                .iter()
                .map(|m| {
                    let (name, duty) = match self.employee(&m.employee) {
                        Ok(employee) => (employee.name, employee.duty),
                        Err(_) => (m.employee.clone(), String::new()),
                    };
                    let lead =
                        if m.employee == team.lead { tr!(l, "（负责人）", " (lead)") } else { String::new() };
                    format!("  - {name}{lead}：{}", crate::base::text::one_line(&duty, 120))
                })
                .collect();
            let page = RecordsPage {
                kind: RecordKind::Goal,
                team: Some(team.id.clone()),
                statuses: None,
                loop_id: None,
                before: None,
                limit: RECENT_GOALS,
            };
            let recent: Vec<String> = self
                .db
                .records_page(&page)?
                .0
                .iter()
                .map(|r| format!("  - {} · {}", row_title(r, l), state_line(r, l)))
                .collect();
            let shared_context = clip(team.shared_context.trim(), SHARED_CONTEXT_MAX);
            let none = tr!(l, "  （没有）", "  (none)");
            out.push(tr!(
                l,
                "{}（{}）· 目录 {}\n成员：\n{}\n共享资料：{}\n最近的目标：\n{}",
                "{} ({}) · folder {}\nMembers:\n{}\nShared context: {}\nLatest goals:\n{}",
                team.name,
                team.id,
                folder.unwrap_or_default(),
                if members.is_empty() { none.clone() } else { members.join("\n") },
                if shared_context.is_empty() { tr!(l, "（没有）", "(none)") } else { shared_context },
                if recent.is_empty() { none } else { recent.join("\n") }
            ));
        }
        Ok(out.join("\n\n"))
    }

    /// Where a run it dispatched stands, from what the run's page shows: its state, what waits on
    /// the person, the latest delivery.
    fn run_status(&self, team: &Team, row: &RecordRow, l: Lang) -> Result<String> {
        let asks = self.run_asks(row, l)?;
        let mut out =
            vec![tr!(l, "「{}」团队 · {} · {}", "{} team · {} · {}", team.name, row_title(row, l), state_line(row, l))];
        for o in &asks.pending {
            out.push(tr!(l, "等用户处理：{} · {}", "Waits on the person: {} · {}", o.title, clip(&o.text, 300)));
            out.extend(
                crate::steward::teams::messages::lettered(&crate::steward::teams::messages::choices(o, l))
                    .into_iter()
                    .map(|c| format!("  {c}")),
            );
        }
        if let Some(r) = &asks.result {
            out.push(tr!(
                l,
                "交付：{}",
                "Delivered: {}",
                clip(&crate::team::run::lead::report::delivery_text(&r.d), 1500)
            ));
        }
        Ok(out.join("\n"))
    }

    fn dispatch(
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
    fn enqueue_dispatch(&self, d: &Dispatch, said: Option<&Message>) -> Result<String> {
        let key = format!("steward:{}", d.said);
        if self.db.dispatched(&d.team, &key)?.is_some() {
            bail!("这条消息已经交给过这个团队了");
        }
        let images = said.map(|m| self.steward_images_of(m)).unwrap_or_default();
        let text = goal_text(d, &self.clock(), self.language());
        self.enqueue_now(&d.team, &text, &images, Origin::Steward { key })
    }

    /// What became of `d`, for the model to tell the person.
    fn dispatch_line(&self, d: &Dispatch, team: &Team, l: Lang) -> Result<String> {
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
    fn draft_open(&self, d: &Dispatch, s: &Settings, now: i64) -> bool {
        d.state == DispatchState::Draft
            && now - d.created_at < DRAFT_LIFE
            && s.team(&d.team) != TeamAccess::Off
            && self.team(&d.team).is_ok()
    }

    /// Where draft `d` went as run `run`, and how that stands: 「交给「X」团队（任务 r），排队中。」.
    fn passed_to(&self, d: &Dispatch, run: &str, l: Lang) -> Result<String> {
        let team = self.team(&d.team).map(|team| team.name).unwrap_or_default();
        let state = match self.db.record(run)? {
            Some(r) => state_line(&r, l),
            None => tr!(l, "任务已经删了", "the run was deleted"),
        };
        Ok(tr!(l, "交给「{team}」团队（任务 {run}），{state}。", "to the {team} team (run {run}), {state}."))
    }

    /// Why draft `d`, which the person named, no longer waits: sent (where to), not sent, its
    /// team no longer open, or too old.
    fn draft_gone(&self, d: &Dispatch, s: &Settings, l: Lang) -> Result<String> {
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
    pub(super) fn open_drafts(&self, s: &Settings) -> Result<Vec<Dispatch>> {
        let now = now_ms();
        Ok(self.db.drafts()?.into_iter().filter(|d| self.draft_open(d, s, now)).collect())
    }

    /// Send draft `d` (with the goal the person edited, if any), logged under message `by`; the
    /// run's id.
    fn send_draft(&self, d: &Dispatch, goal: Option<&str>, by: Option<String>) -> Result<String> {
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
    fn decline_draft(&self, d: &Dispatch) -> Result<bool> {
        let _one = self.steward.dispatching.lock().unwrap();
        self.db.decide_draft(&d.id, None, &d.goal, now_ms())
    }

    /// When the person's message `said` sends a draft or says not to (「派3」, 「不派3」; a bare
    /// 「好」 only for the one draft written for their message before), do it and answer without
    /// the model, unless the message is gone or the caller no longer wants it (`still`). None when
    /// the message says nothing to the drafts.
    pub(super) fn answer_draft_words(&self, said: &Message, still: impl Fn() -> bool) -> Result<Option<Message>> {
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

    async fn tell_run(self: &Arc<Self>, wake: &Wake, s: &Settings, run: &str, text: &str, l: Lang) -> Result<String> {
        let said = answering(wake)?;
        let (_, team, row) = self.dispatched_run(s, run)?;
        if text.is_empty() {
            bail!("text 要写");
        }
        let words = quoted(&said.text, said.via, said.at, &self.clock(), l);
        let message = tr!(
            l,
            "来自用户的管家，转述用户的话：{text}\n\n用户的原话：{words}",
            "From the person's steward, passing on their words: {text}\n\nTheir own words: {words}"
        );
        let to = SessionTarget { member: "lead".into(), subtask: String::new() };
        let action = RecordAction::Message { text: message, images: vec![], to };
        self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action })
            .await
            .map_err(refused)?;
        log(
            self,
            wake,
            ActivityData::Relayed(RelayedLog { run: row.id, team: team.name.clone(), text: clip(text, 300) }),
        )?;
        Ok(tr!(l, "已转给「{}」团队的负责人。", "Passed on to the {} team's lead.", team.name))
    }

    /// Act on #N of the conversation as the person replied: answer a question, decide an
    /// approval, fill in a form or not; only one still open, of a run it dispatched, that the
    /// person saw before writing.
    async fn answer_run(self: &Arc<Self>, wake: &Wake, s: &Settings, r: &Reply, l: Lang) -> Result<String> {
        use crate::steward::store::teams::TeamMessageKind;
        let said = answering(wake)?;
        let n = r.n;
        let (note, at, wechat_at) = self.db.team_message_numbered(n)?.with_context(|| format!("对话里没有 #{n}"))?;
        let event = match note.kind {
            TeamMessageKind::Question => EventKind::QuestionEscalated,
            TeamMessageKind::Approval => EventKind::ApprovalRequested,
            TeamMessageKind::Input => EventKind::InputRequested,
            _ => bail!("#{n} 不是在等用户回复的提问、审批或输入"),
        };
        // Seen where they said it: in WeChat, once it went there before their message.
        let seen = match (said.via, note.wechat) {
            (Via::Wechat, Some(WechatDelivery::Sent | WechatDelivery::Partial)) => {
                wechat_at.is_some_and(|w| w <= said.at)
            }
            (Via::Wechat, Some(_)) => false,
            _ => at <= said.at,
        };
        if !seen {
            bail!("用户写这条消息时还没看到 #{n}");
        }
        let (_, team, row) = self.dispatched_run(s, &note.run)?;
        let key = note.key.clone().unwrap_or_default();
        let asks = self.run_asks(&row, l)?;
        let o = asks
            .pending
            .iter()
            .find(|o| o.decision == key)
            .with_context(|| format!("#{n} 已经有人处理过了，或者团队撤回了"))?;
        let e = self.db.events_of_kinds(&row.id, &[event])?.into_iter().find(|e| e.seq == note.seq);
        let subtask = e.as_ref().and_then(|e| e.subtask.clone()).unwrap_or_default();
        let words = quoted(&said.text, said.via, said.at, &self.clock(), l);
        let options = crate::steward::teams::messages::choices(o, l);
        let picked = match r.choice.as_str() {
            "" => None,
            c => Some(chosen(&options, c).with_context(|| {
                format!("#{n} 没有选项 {c}。选项：\n{}", crate::steward::teams::messages::lettered(&options).join("\n"))
            })?),
        };
        // What the person said beyond the option, passed on to the session that asked.
        let more = (!r.answer.is_empty()).then(|| {
            tr!(
                l,
                "来自用户的管家，转述用户对 #{n} 的补充：{}\n\n用户的原话：{words}",
                "From the person's steward, passing on what they added to #{n}: {}\n\nTheir own words: {words}",
                r.answer
            )
        });
        let (action, more, done) = match note.kind {
            TeamMessageKind::Question => {
                let answer = match (picked, r.answer.as_str()) {
                    (Some(i), "") => options[i].clone(),
                    (Some(i), more) => tr!(l, "{}；{more}", "{}; {more}", options[i]),
                    (None, "") => bail!("answer 要写用户的回答，或者 choice 写用户选的那一项"),
                    (None, answer) => answer.to_string(),
                };
                let note_text = tr!(
                    l,
                    "用户经管家转述的回答。原话：{words}",
                    "The person's answer, passed on by their steward. Their own words: {words}"
                );
                (RecordAction::Answer { key, subtask, answer: answer.clone(), note: note_text }, None, answer)
            }
            TeamMessageKind::Approval => {
                let Some(i) = picked else {
                    bail!(
                        "批准要用户选一项，choice 写它的字母。选项：\n{}\n用户没说清选哪项就先问",
                        crate::steward::teams::messages::lettered(&options).join("\n")
                    )
                };
                if o.actions[i].disabled {
                    bail!("这一项现在不能选：{}。请用户换一项", o.actions[i].help);
                }
                let action: RecordAction = serde_json::from_value(o.actions[i].body.clone())?;
                let label = o.actions[i].label.clone();
                let done = if r.answer.is_empty() { label } else { tr!(l, "{label}；{}", "{label}; {}", r.answer) };
                (action, more, done)
            }
            _ => {
                if o.mode == Some(crate::engine::view::InputMode::Url) {
                    bail!("#{n} 要打开链接填写，只能由用户在 Mac 或手机网页上处理");
                }
                let member =
                    e.as_ref().map(|e| crate::engine::view::text(&e.data.clone().unwrap_or_default()["member"]));
                let member = member.unwrap_or_default();
                let (action, content) = if r.decline {
                    (InputAction::Decline, Value::Null)
                } else {
                    let schema =
                        e.as_ref().and_then(|e| e.data.as_ref()).map(|d| d["schema"].clone()).unwrap_or_default();
                    (InputAction::Accept, form_content(&schema, &r.content, n, l)?)
                };
                let done = match action {
                    InputAction::Decline => tr!(l, "不填", "not filled in"),
                    _ => tr!(l, "填写：{content}", "filled in: {content}"),
                };
                let done = if r.answer.is_empty() { done } else { tr!(l, "{done}；{}", "{done}; {}", r.answer) };
                (
                    RecordAction::Session(SessionAction::Input {
                        key,
                        subtask: subtask.clone(),
                        member,
                        action,
                        content,
                    }),
                    more,
                    done,
                )
            }
        };
        let session = match &action {
            RecordAction::Session(
                SessionAction::Approve { subtask, member, .. } | SessionAction::Input { subtask, member, .. },
            ) => SessionTarget { member: member.clone(), subtask: subtask.clone() },
            _ => SessionTarget::default(),
        };
        self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action })
            .await
            .map_err(refused)?;
        if let Some(text) = more {
            let message = RecordAction::Message { text, images: vec![], to: session };
            self.request_action(&row.id, &ActionRequest { command_id: None, expected_sequence: None, action: message })
                .await
                .map_err(refused)?;
        }
        let answered = AnsweredLog { run: row.id, team: team.name.clone(), n, answer: clip(&done, 300) };
        log(self, wake, ActivityData::Answered(answered))?;
        Ok(tr!(l, "已把 #{n} 的回复转给「{}」团队：{done}", "Passed #{n}'s reply on to the {} team: {done}", team.name))
    }

    /// Why run `row` the steward dispatched cannot be stopped: it delivered or ended. None while
    /// it can.
    pub(super) fn stop_blocked(&self, row: &RecordRow) -> Option<String> {
        use RecordStatus::*;
        (!matches!(row.status, Queued | Starting | Running | Interrupted)).then(|| {
            let l = self.language();
            tr!(l, "这个任务{}，不能再停止", "This run {}, and cannot be stopped", state_line(row, l))
        })
    }

    /// Stop run `row` the steward dispatched, while it has not delivered.
    pub(super) async fn stop_dispatched(self: &Arc<Self>, row: &RecordRow) -> Result<()> {
        if let Some(why) = self.stop_blocked(row) {
            bail!(why);
        }
        let req = ActionRequest { command_id: None, expected_sequence: None, action: RecordAction::Cancel };
        self.request_action(&row.id, &req).await.map(drop).map_err(refused)
    }

    /// The runs it dispatched and has not seen end (accepted, stopped or failed), newest first,
    /// with their teams.
    fn dispatched_lately(&self) -> Result<Vec<(Dispatch, RecordRow)>> {
        let since = now_ms() - DISPATCHED_DAYS * DAY;
        let mut out = vec![];
        for d in self.db.dispatches(since)?.into_iter().rev() {
            let Some(run) = d.run.as_deref() else { continue };
            if let Some(row) = self.db.record(run)? {
                out.push((d, row));
            }
        }
        Ok(out)
    }

    /// What the system prompt says of the teams, for an answer to the person: the teams it may
    /// pass work to, by name, and how it does; none when it may see none.
    pub(super) fn teams_prompt(&self, s: &Settings, l: Lang) -> Result<Option<String>> {
        let teams = self.steward_teams(s)?;
        if teams.is_empty() {
            return Ok(None);
        }
        let list: Vec<String> = teams.iter().map(|(team, _)| format!("- {}（{}）", team.name, team.id)).collect();
        let list = list.join("\n");
        Ok(Some(tr!(
            l,
            "团队（用户允许你给它起草目标的那些，详情用 list_teams 查）：\n{list}\n\n\
             把事交给团队：\n\
             - 用户要你做的事适合交给团队时，用 dispatch 起草目标：goal 写清要达成什么，context 只写团队用得上、它又不知道的背景；用户的原话由 Janus 附上。用户确认了才派出。\n\
             - 拿不准交给哪个团队就先问用户，不要猜；没有合适的团队就直说。你不能新建或修改团队。\n\
             - 照 dispatch 的回答告诉用户怎么确认，不要说已经派出。草稿只有 dispatch 起草的才算：不要在回答里自己写一份草稿让用户确认，不要自己给草稿编号，用户回复了也派不出去。\n\
             - 你不能确认、修改或派出草稿。用户说「确认」「就这样」时，告诉他在应用里点「派出」或回复「派N」，不要说已经确认、会照着执行或「我就发出」。要改草稿就用 dispatch 按用户新说的话另起草一份，旧的让用户点「不用了」或回复「不派N」。\n\
             - 草稿和派出的任务以系统提示末尾列的为准：对话里早先说的草稿可能已经派出、不派或过期，用户在应用里派出时 Janus 会在对话里写一句。\n\
             - 团队的提问、等你审批、等你输入、交付、失败由 Janus 写进对话，前三种带编号 #N。用户回复 #N 时用 answer_run：用户选了哪项就写 choice，还说了别的就写进 answer，填写就按字段写 content；不替用户决定，拿不准用户选哪项、要填什么就先问。补充要求用 tell_run；要停用 stop_run。只对你派出的任务这样做。\n\
             - 验收只能由用户在 Mac 或手机网页上做，你没有这个工具。",
            "Teams (teams the person lets you draft goals for; details with list_teams):\n{list}\n\n\
             Passing work to a team:\n\
             - When what the person asks suits a team, draft a goal with dispatch: `goal` says what is to be achieved, `context` only background the team needs and does not know; Janus adds the person's own words. It goes once the person says so.\n\
             - When unsure which team, ask the person; never guess. When no team fits, say so. You cannot create teams or change teams.\n\
             - Tell the person how to send it as dispatch's answer says; never say it went. Only what dispatch drafts is a draft: never write one out in your answer for the person to confirm, and never number drafts yourself; such a draft cannot be sent whatever the person replies.\n\
             - You cannot confirm, change or send a draft. When the person says \"ok\" or \"go ahead\", tell them to press Send in the app or reply \"send N\"; never say it is confirmed, will be done, or that you will send it. To change a draft, draft another with delegate from what the person now said, and have them drop the old one (No Thanks, or \"skip N\").\n\
             - The drafts and runs listed at the end of this system prompt are how things stand: a draft talked of earlier may have gone, been dropped or lapsed; when the person sends one from the app, Janus writes a line into the conversation.\n\
             - Janus writes the teams' questions, approvals, forms, deliveries and failures into the conversation, the first three numbered #N. When the person replies to #N, use answer_run: the option they picked as `choice`, anything else they said in `answer`, a form's values by field in `content`; never decide for them, and ask when unsure which option they mean or what to fill in. More to a goal goes with tell_run; stop with stop_run. Only for runs you dispatched.\n\
             - Accepting a delivery is for the person, on the Mac or the phone's web page; you have no tool for it."
        )))
    }

    /// The end of the system prompt of an answer: the runs it dispatched that have not ended and the
    /// drafts waiting, a line each, so it knows where they stand without a tool.
    pub(super) fn teams_prompt_tail(&self, s: &Settings, l: Lang) -> Result<String> {
        if self.steward_teams(s)?.is_empty() {
            return Ok(String::new());
        }
        use RecordStatus::*;
        let mut lines: Vec<String> = vec![];
        for (d, row) in self.dispatched_lately()? {
            // A team turned off is not the steward's to see.
            if matches!(row.status, Accepted | Cancelled | Failed) || s.team(&d.team) == TeamAccess::Off {
                continue;
            }
            let team = self.team(&d.team).map(|team| team.name).unwrap_or_default();
            let from =
                d.code.map(|code| tr!(l, "（草稿 {code} 派出的）", " (sent as draft {code})")).unwrap_or_default();
            lines.push(format!("- {} · {team} · {} · {}{from}", row.id, row_title(&row, l), state_line(&row, l)));
        }
        for d in self.open_drafts(s)? {
            let team = self.team(&d.team).map(|team| team.name).unwrap_or_default();
            let code = d.code.unwrap_or_default();
            lines.push(tr!(
                l,
                "- 草稿 {code} · {team} · {} · 等用户确认",
                "- Draft {code} · {team} · {} · waits for the person's go",
                goal_title(&d.goal)
            ));
        }
        // Said when there is none too: a draft talked of earlier is not one still waiting.
        if lines.is_empty() {
            return Ok(tr!(
                l,
                "\n\n（没有等用户确认的草稿，也没有你派出、还没结束的任务。）",
                "\n\n(No draft waits for the person's go, and no run you dispatched is under way.)"
            ));
        }
        Ok(tr!(
            l,
            "\n\n（你派出、还没结束的任务，和等用户确认的草稿；这里没有的草稿都不在等：\n{}）",
            "\n\n(Runs you dispatched that have not ended, and drafts waiting for the person's go; a draft not here waits no more:\n{})",
            lines.join("\n")
        ))
    }

    /// The steward's teams page: how dispatching goes, each team with what the
    /// steward may do there (the choices, and what turning one on sends where), and the runs it
    /// dispatched this week; with the goals waiting for the person's go (shown over the conversation).
    // @project-doc docs/domains/20261206-steward_teams.md#teams
    pub(super) fn teams_view(&self, s: &Settings, c: &Clock, l: Lang) -> Result<Value> {
        let rows: Vec<Value> = self
            .teams()?
            .iter()
            .map(|team| json!({ "id": team.id, "name": team.name, "path": team.path, "access": s.team(&team.id) }))
            .collect();
        let choice =
            |a: TeamAccess, label: String, detail: String| json!({ "access": a, "label": label, "detail": detail });
        let step = |title: String, detail: String| json!({ "title": title, "detail": detail });
        let team = |id: &str| self.team(id).map(|team| team.name).unwrap_or_default();
        let drafts: Vec<Value> = self
            .open_drafts(s)?
            .iter()
            .map(|d| {
                let code = d.code.unwrap_or_default();
                json!({
                    "id": d.id,
                    "code": code,
                    "team": team(&d.team),
                    "title": goal_title(&d.goal),
                    "goal": d.goal,
                    "context": d.context,
                    "words": quoted(&d.words, d.via, d.said_at, c, l),
                    "at": c.date_time(d.created_at, l),
                    "hint": match d.via {
                        Via::Wechat => Some(tr!(l, "也可以在微信里回复「派{code}」", "Or reply \"dispatch {code}\" in WeChat")),
                        Via::App => None,
                    },
                })
            })
            .collect();
        // The runs dispatched this week, newest first, each with how it stands.
        let dispatched: Vec<Value> = self
            .dispatched_lately()?
            .iter()
            .map(|(d, row)| {
                let pill = row_label(row, l);
                json!({
                    "run": row.id,
                    "team": team(&d.team),
                    "title": row_title(row, l),
                    "state": pill.text,
                    "tone": pill.tone,
                    "at": c.date_time(d.created_at, l),
                    "via": via_name(d.via, l),
                })
            })
            .collect();
        Ok(json!({
            "flow": [
                step(tr!(l, "你说一句", "You say it"), tr!(
                    l,
                    "在 Mac 上或微信里，像平时一样说要做什么。只有回答你的消息时，管家才会把事交给团队；写简报和归纳时都不会。",
                    "On the Mac or in WeChat, say what you want done as you always do. The steward passes work on only when answering you; never while writing a brief or organizing."
                )),
                step(tr!(l, "管家选团队、写目标", "It picks a team and writes the goal"), tr!(
                    l,
                    "它按 Wiki 和这次的对话选一个下面打开了的团队，写好目标和用得上的背景。Janus 把你的原话原样附在目标里，负责人以原话为准。",
                    "From its wiki and this conversation it picks one of the teams opened below, and writes the goal with the background that helps. Janus attaches your own words as they are, and the lead goes by them."
                )),
                step(tr!(l, "你确认了才派出", "Dispatched once you say so"), tr!(
                    l,
                    "目标写成草稿列在对话上方，你点「派出」或回复「派N」才进派发队列；不想派就点「不用了」或回复「不派N」。",
                    "The goal is a draft above the conversation; it goes into the dispatch queue once you click Dispatch or reply \"dispatch N\". Click No Thanks, or reply \"skip N\", to drop it."
                )),
                step(tr!(l, "团队做，消息回到对话", "The team works, and you hear back"), tr!(
                    l,
                    "团队提问、等你审批或输入、交付、失败和停止时，Janus 把消息写进对话，从微信说的也发回微信。回复「#N」就能回答提问、审批或输入，管家照你的话转给团队，不替你拿主意；验收在 Mac 或手机网页上做。",
                    "When the team asks, waits for your approval or input, delivers, fails or stops, Janus writes it into the conversation, and to WeChat when you asked there. Reply to #N to answer a question, an approval or a form, and the steward passes it on as you said it, deciding nothing for you; acceptance is done on the Mac or the phone's web page."
                )),
            ],
            "rows": rows,
            "choices": [
                choice(TeamAccess::Off, tr!(l, "不能派", "Off"), tr!(l, "管家看不到这个团队", "The steward does not see this team")),
                choice(TeamAccess::Ask, tr!(l, "先问我", "Ask me"), tr!(l, "管家写好目标，你确认了才派出", "It writes the goal; dispatched once you say so")),
            ],
            "note": tr!(
                l,
                "打开的团队，管家会看到它的名字、成员、共享资料的开头和最近的目标，这些会发给管家的模型（{}）；派出的目标（你的原话和它补充的背景）会发给团队 Agent 的模型。没打开的团队，管家看不到，名字也不会出现。",
                "For a team turned on, the steward sees its name, members, the start of its shared context and latest goals, which go to the steward's model ({}); a goal it dispatches (your words and the background it adds) goes to the team's agents' models. A team left off is not shown to it, not even by name.",
                format!("{} · {}", s.endpoint(), s.model)
            ),
            "drafts": drafts,
            "dispatched": dispatched,
            "dispatchedNote": tr!(
                l,
                "最近 {DISPATCHED_DAYS} 天管家派出的任务，新的在前",
                "Runs the steward dispatched in the last {DISPATCHED_DAYS} days, newest first"
            ),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{draft_meant, draft_words};
    use crate::steward::store::teams::{Dispatch, DispatchState};
    use crate::steward::store::{Message, MessageKind, Via};

    fn draft(code: i64, said: &str, at: i64) -> Dispatch {
        Dispatch {
            id: format!("d{code}"),
            said: said.into(),
            via: Via::App,
            said_at: at,
            words: String::new(),
            team: "site".into(),
            goal: String::new(),
            context: String::new(),
            state: DispatchState::Draft,
            code: Some(code),
            run: None,
            created_at: at,
            decided_at: None,
        }
    }

    fn said(at: i64) -> Message {
        Message {
            id: "u2".into(),
            kind: MessageKind::User,
            text: "不派".into(),
            at,
            via: Via::App,
            images: vec![],
            looked: vec![],
        }
    }

    #[test]
    fn a_draft_written_in_the_same_millisecond_is_one_the_person_answers() {
        let id = |d: Option<Option<Dispatch>>| d.map(|d| d.map(|d| d.id));
        let all = |_: &Dispatch| true;
        // The answer came within the millisecond the draft was kept: it still answers it.
        assert_eq!(
            id(draft_meant(vec![draft(1, "u1", 100)], all, None, &said(100), Some("u1"))),
            Some(Some("d1".into()))
        );
        assert_eq!(
            id(draft_meant(vec![draft(1, "u1", 100)], all, Some(1), &said(100), Some("u1"))),
            Some(Some("d1".into()))
        );
        // One written after the person spoke is not what they meant.
        assert_eq!(id(draft_meant(vec![draft(1, "u1", 101)], all, None, &said(100), Some("u1"))), None);
        assert_eq!(id(draft_meant(vec![draft(1, "u1", 101)], all, Some(1), &said(100), Some("u1"))), Some(None));
        // A bare answer needs the one draft, written for the message just before.
        assert_eq!(id(draft_meant(vec![draft(1, "u0", 90)], all, None, &said(100), Some("u1"))), None);
        assert_eq!(
            id(draft_meant(vec![draft(1, "u0", 90), draft(2, "u1", 95)], all, None, &said(100), Some("u1"))),
            None
        );
    }

    /// A number finds its draft whether or not it still waits, so the person hears what became of
    /// it; a bare answer counts only the drafts still waiting.
    #[test]
    fn a_number_finds_a_decided_draft_and_a_bare_answer_only_waiting_ones() {
        let id = |d: Option<Option<Dispatch>>| d.map(|d| d.map(|d| d.id));
        let sent = Dispatch { state: DispatchState::Dispatched, run: Some("r1".into()), ..draft(1, "u0", 90) };
        let waiting = |d: &Dispatch| d.state == DispatchState::Draft;
        let recent = || vec![sent.clone(), draft(2, "u1", 95)];
        assert_eq!(id(draft_meant(recent(), waiting, Some(1), &said(100), None)), Some(Some("d1".into())));
        assert_eq!(id(draft_meant(recent(), waiting, None, &said(100), Some("u1"))), Some(Some("d2".into())));
        // The same number again later: the newest is the one meant.
        let again = Dispatch { id: "d1b".into(), ..draft(1, "u1", 96) };
        assert_eq!(
            id(draft_meant(vec![sent.clone(), again], waiting, Some(1), &said(100), None)),
            Some(Some("d1b".into()))
        );
    }

    #[test]
    fn draft_words_are_read_only_when_plain() {
        assert_eq!(draft_words("派3"), Some((true, Some(3))));
        assert_eq!(draft_words(" 派 #12。"), Some((true, Some(12))));
        assert_eq!(draft_words("不派2"), Some((false, Some(2))));
        assert_eq!(draft_words("好的！"), Some((true, None)));
        assert_eq!(draft_words("派吧"), Some((true, None)));
        assert_eq!(draft_words("send 4"), Some((true, Some(4))));
        assert_eq!(draft_words("确认以上草稿。"), Some((true, None)));
        // Anything more is a message for the model.
        assert_eq!(draft_words("派3个人去做"), None);
        assert_eq!(draft_words("好，不过先改一下目标"), None);
        assert_eq!(draft_words("派出所在哪"), None);
    }

    /// The steward sees only the teams the person lets it: each with its folder, its members
    /// (the lead marked, one whose employee is gone by its id), its shared context and its goals.
    #[test]
    fn the_steward_lists_only_the_teams_it_may_see() {
        use crate::base::lang::Lang;
        use serde_json::json;
        let dir = crate::base::scratch::dir("steward-list-teams");
        let app = crate::app::test_app(&dir);
        let agent = crate::agents::test_agent("codex-1", "codex", json!({ "options": { "controls": [] } }));
        app.db.put_config(crate::store::db::ConfigKind::Agent, "codex-1", &agent, 1).unwrap();
        let employee = |id: &str, name: &str, duty: &str| {
            let body = json!({ "id": id, "name": name, "duty": duty, "agent": "codex-1", "lead": true });
            app.save_employee(&crate::base::testkit::input(body)).unwrap();
        };
        employee("ada", "Ada", "Plans the work");
        employee("bob", "Bob", "Writes the code");
        let folder = dir.join("site");
        std::fs::create_dir_all(&folder).unwrap();
        let team = |name: &str, context: &str| {
            let body = json!({ "name": name, "path": folder.to_string_lossy(), "lead": "ada",
                "members": [{ "employee": "ada" }, { "employee": "bob" }], "sharedContext": context });
            app.save_team(&crate::base::testkit::input(body)).unwrap()
        };
        let (seen, hidden) = (team("Site", "Deploy on Fridays"), team("Secret", ""));
        let mut settings = super::Settings::default();
        assert_eq!(app.list_teams(&settings, Lang::En).unwrap(), "The person lets you pass work to no team yet.");

        settings.teams.insert(seen.id.clone(), super::TeamAccess::Ask);
        settings.teams.insert(hidden.id.clone(), super::TeamAccess::Off);
        app.db.delete_config(crate::store::db::ConfigKind::Employee, "bob").unwrap();
        let listed = app.list_teams(&settings, Lang::En).unwrap();
        assert_eq!(
            listed,
            format!(
                "Site ({}) · folder site\nMembers:\n  - Ada (lead)：Plans the work\n  - bob：\n\
                 Shared context: Deploy on Fridays\nLatest goals:\n  (none)",
                seen.id
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
