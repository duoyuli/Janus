//! What a chat does with the work it dispatches: hands it out, adds to it or sends it back, looks at
//! it, stops it.

use super::ends::{READ, end_of, last_told};
use super::{Passed, WorksFor};
use crate::Solos;
use crate::solo::Solo;
use crate::solo::copy::ChatCopy;
use anyhow::{Context, Result, bail};
use janus_agents::AgentView;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::text::{clip, joined_zh};
use janus_base::{tr, wire_enum};
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_model::chat::{ChatChanges, NewChat};
use janus_model::dispatch::{HandedWhy, WorkDispatched, WorkStopped};
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind};
use janus_model::run::origin::{NewGoal, Origin};
use janus_model::session::number;
use janus_model::who::Who;
use janus_model::worktrees::{self, Checkout};
use janus_session::watch::LOOP_REPEAT;
use janus_session::{RecordSnapshot, SendTo, Steer, row_title};
use serde::Deserialize;
use serde_json::{Value, json};

/// How much of a piece of work's own words the chat that dispatched it is told.
pub(super) const SAID_SHOWN: usize = 6000;

/// How much of them the list of all work says.
const SAID_LISTED: usize = 200;

/// How many of its last steps one piece of work is shown with, and how much of each.
const STEPS_SHOWN: usize = 20;
const STEP_SHOWN: usize = 200;

wire_enum! {
    /// Where a piece of dispatched work stands, as its chat's agent reads it.
    enum WorkState {
        Queued = "queued",
        Working = "working",
        /// It asked the person something and goes on once they answered.
        WaitsForUser = "waits_for_user",
        /// Its Agent is out of quota, and the person says how it goes on.
        OutOfQuota = "out_of_quota",
        Done = "done",
        Stopped = "stopped",
        Failed = "failed",
    }
}

impl WorkState {
    /// Whether it may still change files without being told anything more.
    fn goes_on(self) -> bool {
        matches!(self, WorkState::Queued | WorkState::Working | WorkState::WaitsForUser | WorkState::OutOfQuota)
    }
}

/// What `dispatch` takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    goal: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    uncommitted: bool,
    #[serde(default)]
    id: String,
    /// The question or approval `goal` answers, by its number (`#4`); by its key it takes `id` too.
    #[serde(default)]
    question: String,
}

/// What `dispatched` and `stop` take.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Which {
    #[serde(default)]
    id: String,
}

fn read<T: serde::de::DeserializeOwned>(args: &Value, l: Lang) -> Result<T> {
    let args = if args.is_null() { json!({}) } else { args.clone() };
    serde_json::from_value(args).with_context(|| l.pick("参数不对", "Bad arguments"))
}

impl Solos {
    /// `dispatch`: a new piece of work, or more for one handed out already (`id`).
    // @project-doc docs/domains/20261120-chats.md#dispatching
    pub(super) async fn dispatch_work(&self, solo: &Solo, args: &Value) -> Result<Value> {
        let l = solo.hub.lang;
        let order: Order = read(args, l)?;
        if order.goal.trim().is_empty() {
            bail!(l.pick("goal 不能为空", "goal must be given"));
        }
        let _one = self.dispatching.handing.lock().await;
        if !order.id.is_empty() {
            if order.uncommitted || !order.title.is_empty() || !order.to.is_empty() {
                bail!(l.pick(
                    "写了 id 就是给原来的人接着做，不能再写 title、to、uncommitted",
                    "With id the same person goes on: leave out title, to and uncommitted"
                ));
            }
            return match order.question.as_str() {
                "" => self.tell_work(solo, &order).await,
                key => self.answer_work(solo, &order, key).await,
            };
        }
        if let Some(n) = number::of(&order.question) {
            let said = self.answer_numbered(&solo.hub.id, n, &order.goal, l).await?;
            return Ok(json!({ "note": said }));
        }
        if !order.question.is_empty() {
            bail!(l.pick("回答问题时 id 也要写", "Give the id too when you answer a question"));
        }
        let project = self.library.project(solo.project.as_deref().unwrap_or_default())?;
        let who = self.who_named(order.to.trim(), l)?;
        self.folder_free(solo, "")?;
        let goal = order.goal.trim();
        let title = if order.title.trim().is_empty() { goal } else { order.title.trim() };
        let id = match who.one() {
            Some(one) => {
                let origin = RecordOrigin::Chat { chat_id: solo.hub.id.clone() };
                let start = NewChat { who: one, project: project.id, carry: order.uncommitted, ..NewChat::default() };
                self.open_for_work(start, origin, title)?
            }
            None => {
                let origin = Origin::Chat { id: solo.hub.id.clone() };
                let carry = order.uncommitted;
                let goal = NewGoal { project: project.id, who, goal: goal.into(), carry, origin, ..NewGoal::default() };
                let id = self.runs.enqueue(goal).await?;
                if !order.title.trim().is_empty() {
                    // The run is there by now, whatever it is called.
                    janus_base::config::logged(
                        self.k.db.set_title(&id, LogOwner::Run, title),
                        "titling a dispatched run",
                    );
                }
                id
            }
        };
        let row = self.k.db.record(&id)?.context("没有这个记录")?;
        let owner = row.kind.owner();
        let who = self.library.who_does(&row, l)?;
        let line = joined_zh(&[&format!("把「{title}」派给"), &who]);
        self.sessions.emit(
            solo,
            ev(EventKind::WorkDispatched, Actor::Lead, line).data(json!(WorkDispatched { id: id.clone(), owner })),
        );
        if owner == LogOwner::Solo {
            return self.begin_work(solo, &row, &who, goal).await;
        }
        Ok(json!({ "id": id, "who": who }))
    }

    /// Send `goal` to the chat `row` just opened for it with `who`. The work is there whether or not it gets
    /// there, so what the agent reads always has its id: told only of an error, it would hand it out again.
    pub(crate) async fn begin_work(&self, solo: &Solo, row: &RecordRow, who: &str, goal: &str) -> Result<Value> {
        let name = solo.hub.lead()?.name.clone();
        let mut told = json!({ "id": row.id, "who": who });
        if let Err(err) = self.pass_to_chat(&row.id, WorksFor::Chat(&name), &|_| goal.to_string()).await {
            told["sent"] = json!(false);
            told["note"] = json!(tr!(
                solo.hub.lang,
                "这件事已经建好，但 goal 没有送到：{err:#}。不要另派一件：用 dispatched 看它现在怎样，能接着做就带上这个 id 再发一次；还是不行就告诉用户。",
                "This work was made, but goal did not get there: {err:#}. Do not hand it out anew: see how it stands with dispatched, and if it can go on, send goal again with this id; if that fails too, tell the user."
            ));
        }
        Ok(told)
    }

    /// The answer to question `key` of a piece of work. It counts for no going back and forth: whoever
    /// asked waits for it.
    async fn answer_work(&self, solo: &Solo, order: &Order, key: &str) -> Result<Value> {
        let row = self.work_of(solo, &order.id)?;
        let (place, l) = (solo.hub.id.as_str(), solo.hub.lang);
        let stands = match number::of(key) {
            Some(n) => {
                let asked = self.k.db.numbered(place, n)?.filter(|asked| asked.record_id == row.id);
                asked.with_context(|| tr!(l, "这件事没有问过你 {key}", "This work did not ask you {key}"))?;
                self.answer_numbered(place, n, &order.goal, l).await?
            }
            None => self.answer_question(place, &row.id, key, &order.goal, l).await?,
        };
        Ok(json!({ "id": row.id, "note": stands }))
    }

    /// More for a piece of work already handed out: whoever has it goes on with it.
    async fn tell_work(&self, solo: &Solo, order: &Order) -> Result<Value> {
        let l = solo.hub.lang;
        let row = self.work_of(solo, &order.id)?;
        let id = row.id.as_str();
        if row.status == RecordStatus::Cancelled {
            bail!(l.pick(
                "它已经停止，不能接着做；用户停的，没让你接着就不要再派",
                "It was stopped for good. If the user stopped it, do not hand it out again unless they ask"
            ));
        }
        if self.goes_in_circles(solo, &row)? {
            bail!(tr!(
                l,
                "没有发：这件事已经来回 {} 次，没有新的改动。停下来，把卡在哪里、有哪些选择告诉用户；用户说了话之后可以再发。",
                "Not sent: this went back and forth {} times with nothing new changed. Stop, and tell the user where it is stuck and what the choices are; you can send again once they have said something.",
                LOOP_REPEAT
            ));
        }
        self.folder_free(solo, id)?;
        let name = solo.hub.lead()?.name.clone();
        let words = order.goal.trim();
        let left = match row.kind {
            RecordKind::Solo(_) => {
                self.pass_to_chat(id, WorksFor::Chat(&name), &|_| words.to_string()).await? == Passed::Left
            }
            RecordKind::Goal => {
                self.runs.tell_from_chat(id, &name, words).await?;
                false
            }
        };
        let mut told = json!({ "id": id, "sent": true });
        let open = self.sessions.first_with(Some(&solo.hub.id))?.into_iter().find(|q| q.run == id);
        if let Some(n) = open.map(|q| self.k.db.number_of(&solo.hub.id, id, &q.key)).transpose()?.flatten() {
            told["note"] = json!(tr!(
                l,
                "它问你的 {} 还没回答：question 写这个编号再发一次才算回答",
                "What it asked you, {0}, is still open: send the answer again with question {0}",
                number::named(n)
            ));
        }
        if left {
            told["note"] = json!(l.pick(
                "它的 Agent 额度用完了，在等用户决定怎么接着做；你说的留在那里，接着做时它会读到",
                "Its Agent is out of quota and it waits for the user to say how it goes on; what you said is left there and read then"
            ));
        }
        Ok(told)
    }

    /// `dispatched`: every piece of work the chat handed out, or one of them (`id`) with more of it.
    pub(super) fn dispatched_work(&self, solo: &Solo, args: &Value) -> Result<Value> {
        let l = solo.hub.lang;
        let which: Which = read(args, l)?;
        let mut told = match which.id.as_str() {
            "" => {
                let rows = self.k.db.dispatched_by_chat(&solo.hub.id)?;
                let work = rows.iter().map(|row| self.standing(row, l)).collect::<Result<Vec<_>>>()?;
                json!({ "work": work })
            }
            id => {
                let row = self.work_of(solo, id)?;
                let mut told = self.standing(&row, l)?;
                told["said"] = json!(clip(&self.end_of_work(&row, l)?.map(|e| e.1).unwrap_or_default(), SAID_SHOWN));
                told["copy"] = self.copy_of_work(&row)?;
                told["lately"] = json!(self.steps(&row)?);
                told
            }
        };
        if let Some(other) = self.folder_busy(solo) {
            told["folderBusy"] = json!(other);
        }
        Ok(told)
    }

    /// `stop`: an Agent's turn ends; so does a team's run, or its round once it delivered.
    pub(super) async fn stop_work(&self, solo: &Solo, args: &Value) -> Result<Value> {
        let l = solo.hub.lang;
        let which: Which = read(args, l)?;
        let row = self.work_of(solo, &which.id)?;
        let id = row.id.as_str();
        if self.k.db.taken_over(id)? {
            bail!(l.pick("用户已经接手了这件事，不要替用户停", "The user took this work over; it is theirs to stop"));
        }
        // Nothing tells the chat of the end meanwhile: it is the chat's own.
        let _telling = self.dispatching.telling.lock().await;
        match row.kind {
            RecordKind::Goal => self.runs.stop(id).await?,
            // By its log, as its state is told: a turn that is about to begin is not one yet in memory.
            RecordKind::Solo(_) => {
                let live = self.solo(id).filter(|_| matches!(self.end_of_work(&row, l), Ok(None)));
                let live = live.context(l.pick("它现在没有在做", "It is not at work now"))?;
                self.sessions.send_steer(&*live, SendTo::LEAD, Steer::Interrupt)?;
            }
        }
        let stopped = WorkStopped { id: id.into(), until: self.k.db.max_seq(id)? };
        let line = format!("停下「{}」", row_title(&row, Lang::Zh));
        self.sessions.emit(solo, ev(EventKind::WorkStopped, Actor::Lead, line).data(json!(stopped)));
        Ok(json!({ "id": id, "stopped": true }))
    }

    /// Record `id`, when the chat dispatched it.
    fn work_of(&self, solo: &Solo, id: &str) -> Result<RecordRow> {
        let row = self.k.db.record(id)?.filter(|r| r.origin.chat_id() == Some(solo.hub.id.as_str()));
        row.with_context(|| {
            tr!(
                solo.hub.lang,
                "你没有派出过「{id}」，用 dispatched 看有哪些",
                "You handed out no “{id}”; see dispatched for what there is"
            )
        })
    }

    /// Who `named` is, by id or name, of those work can go to (`roster`): an Agent that can work now, or
    /// a team.
    fn who_named(&self, named: &str, l: Lang) -> Result<Who> {
        let agents = self.agents.agents()?;
        let called: Vec<&AgentView> = match agents.iter().find(|a| a.agent.id == named) {
            Some(a) => vec![a],
            None => agents.iter().filter(|a| a.agent.name == named).collect(),
        };
        let ready: Vec<&&AgentView> = called.iter().filter(|a| a.ready()).collect();
        if let [a] = ready[..] {
            return Ok(Who::Agent(a.agent.id.clone()));
        }
        let presets = self.library.presets()?;
        let team = presets.iter().find(|p| p.id == named).or_else(|| presets.iter().find(|p| p.name == named));
        if let Some(p) = team.filter(|_| called.is_empty()) {
            return Ok(Who::Preset(p.id.clone()));
        }
        let why = if named.is_empty() {
            l.pick("派新的事要用 to 写明交给谁。", "Say in `to` who new work goes to.").to_string()
        } else if ready.len() > 1 {
            tr!(l, "不止一个 Agent 叫「{named}」，写 id。", "More than one Agent is called “{named}”: give the id.")
        } else if let Some(a) = called.first() {
            let how = a.pill(l).text;
            tr!(l, "Agent「{named}」现在用不了：{how}。", "Agent “{named}” cannot work now: {how}.")
        } else if self.library.employee_named(named).is_ok() {
            tr!(
                l,
                "「{named}」是数字员工，活只能派给 Agent 或团队。",
                "“{named}” is a digital employee; work goes only to an Agent or a team."
            )
        } else {
            tr!(l, "没有叫「{named}」的 Agent 或团队。", "No Agent or team is called “{named}”.")
        };
        let roster = self.roster(l);
        bail!(tr!(l, "没有派出去：{why}可以派给：\n{roster}", "Not handed out. {why} Who there is:\n{roster}"))
    }

    /// Outside a Git repository work is done in the folder itself, so one piece at a time: refused while
    /// another a chat of the project handed out, `but` this one, may still change it.
    fn folder_free(&self, solo: &Solo, but: &str) -> Result<()> {
        if Checkout::of(&solo.hub.workdir)?.is_some() {
            return Ok(());
        }
        let l = solo.hub.lang;
        for head in self.k.db.record_heads()? {
            if head.project != solo.project || head.chat_id.is_none() || head.id == but {
                continue;
            }
            let Some(row) = self.k.db.record(&head.id)? else { continue };
            if self.state_of(&row, l)?.goes_on() {
                let title = row_title(&row, l);
                bail!(tr!(
                    l,
                    "没有派出去：这个文件夹不是 Git 仓库，派出的人直接改里面的文件，一次只能派一件。「{title}」（{}）还没结束，等它结束再派。",
                    "Not handed out: this folder is not a Git repository, so whoever works changes its files directly, one piece at a time. “{title}” ({}) is not over yet; wait for it to end.",
                    row.id
                ));
            }
        }
        Ok(())
    }

    /// What else changes the folder of the chat's repository itself now, by its title.
    fn folder_busy(&self, solo: &Solo) -> Option<String> {
        let top = Checkout::of(&solo.hub.workdir).ok().flatten()?.top;
        self.runs.run_in_folder(&top).or_else(|| self.chat_there(&top, &solo.hub.id))
    }

    /// Whether the chat told `row` the same `LOOP_REPEAT` times over since the person last said something
    /// to it, and nothing new was changed there meanwhile.
    fn goes_in_circles(&self, solo: &Solo, row: &RecordRow) -> Result<bool> {
        let said = self.k.db.events_of_kinds(&solo.hub.id, &[EventKind::UserMessage])?;
        let word = said.iter().rfind(|e| e.actor() == Actor::User).map_or(0, |e| e.ts);
        let changed = [EventKind::ChatChanges, EventKind::RunMerged, EventKind::ResultSubmitted];
        let kinds = [&changed[..], &[EventKind::UserMessage]].concat();
        let evs = self.k.db.events_of_kinds(&row.id, &kinds)?;
        let since = evs.iter().rposition(|e| changed.contains(&e.kind())).map_or(0, |i| i + 1);
        let told = evs[since..].iter().filter(|e| e.ts > word && last_told(std::slice::from_ref(e)).is_some());
        Ok(told.count() >= LOOP_REPEAT as usize)
    }

    /// How `row` ended, when it did, and what it said.
    fn end_of_work(&self, row: &RecordRow, l: Lang) -> Result<Option<(HandedWhy, String)>> {
        let events = self.k.db.events_of_kinds(&row.id, &READ)?;
        Ok(end_of(&events, row.kind, l).map(|e| (e.why, e.said)))
    }

    fn state_of(&self, row: &RecordRow, l: Lang) -> Result<WorkState> {
        if row.status == RecordStatus::Queued {
            return Ok(WorkState::Queued);
        }
        if !self.asks_of_work(row, l).is_empty() {
            return Ok(WorkState::WaitsForUser);
        }
        Ok(match self.end_of_work(row, l)? {
            None => WorkState::Working,
            Some((HandedWhy::Done | HandedWhy::Asked, _)) => WorkState::Done,
            Some((HandedWhy::Stopped, _)) => WorkState::Stopped,
            Some((HandedWhy::Failed, _)) => WorkState::Failed,
            Some((HandedWhy::OutOfQuota, _)) => WorkState::OutOfQuota,
        })
    }

    /// What `row` waits on the person for, each in a line.
    fn asks_of_work(&self, row: &RecordRow, l: Lang) -> Vec<String> {
        match row.status {
            RecordStatus::Cancelled => vec![],
            _ => self.waits_for_person(row, l),
        }
    }

    /// `row` in a few words, as `dispatched` lists it.
    fn standing(&self, row: &RecordRow, l: Lang) -> Result<Value> {
        let state = self.state_of(row, l)?;
        let mut told = json!({
            "id": row.id, "title": row_title(row, l), "who": self.library.who_does(row, l)?, "state": state.as_str(),
        });
        if row.kind == RecordKind::Goal {
            told["team"] = json!(true);
        }
        let asks = self.asks_of_work(row, l);
        if !asks.is_empty() {
            told["waitsFor"] = json!(asks);
        }
        if self.k.db.taken_over(&row.id)? {
            told["takenOver"] = json!(l.pick(
                "用户自己接手了，之后的结果不会送来；没让你管就不要动它",
                "The user took it over: what comes of it is not sent to you; leave it alone unless they ask"
            ));
        }
        if let Some((_, said)) = self.end_of_work(row, l)?.filter(|(_, said)| !said.trim().is_empty()) {
            told["said"] = json!(clip(said.trim(), SAID_LISTED));
        }
        if let Some(left) = self.left_of(row)? {
            told["filesNotMerged"] = json!(left.files);
        }
        Ok(told)
    }

    /// What the copy of chat `row` has that the person's branch does not, as last looked at.
    fn left_of(&self, row: &RecordRow) -> Result<Option<ChatChanges>> {
        let last = self.k.db.latest_event(&row.id, EventKind::ChatChanges)?.and_then(|e| e.data);
        Ok(last.and_then(|d| serde_json::from_value(d).ok()))
    }

    /// The copy one person works in, for whoever checks and merges it; null for work done elsewhere.
    pub(super) fn copy_of_work(&self, row: &RecordRow) -> Result<Value> {
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(copy) = ChatCopy::of(&snapshot).filter(|_| row.kind != RecordKind::Goal) else {
            return Ok(Value::Null);
        };
        let root = self.copy_root(&row.id);
        let left = self.left_in(&row.id, &copy, &copy.tip()).unwrap_or_default();
        let commit = worktrees::head_of(&root);
        let tip = copy.tip();
        let mut told = json!({
            "path": root.written(), "commit": commit, "branch": copy.snap.branch,
            // Git merges it with --ff-only only then.
            "onTopOfBranch": commit.as_deref().is_some_and(|c| worktrees::is_ancestor(&root, &tip, c)),
            "notCommitted": !worktrees::uncommitted(&root).is_empty(),
            "changedFiles": left.own,
        });
        if let Some(carried) = &copy.snap.carried {
            told["carried"] = json!({ "commit": carried.commit, "files": carried.files, "leftOut": carried.left_out });
        }
        Ok(told)
    }

    /// The last things done in `row`, each in a line, the oldest first.
    fn steps(&self, row: &RecordRow) -> Result<Vec<String>> {
        let kinds = [EventKind::ToolStarted, EventKind::ToolCall, EventKind::MemberMessage];
        let mut last = self.k.db.last_events_of(&row.id, &kinds, STEPS_SHOWN)?;
        last.reverse();
        let line = |e: &Event| match e.kind() {
            EventKind::MemberMessage => e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or(&e.text).to_string(),
            _ => e.text.clone(),
        };
        Ok(last.iter().map(|e| janus_base::text::one_line(&line(e), STEP_SHOWN)).filter(|s| !s.is_empty()).collect())
    }
}
