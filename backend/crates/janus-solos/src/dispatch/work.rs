//! What the project hub does with the work it hands out, in a chat or as a Loop: hands it out, says more or
//! sends it back, stops it. How it stands is in `status`.

use super::{Hands, Passed};
use crate::Solos;
use crate::solo::Solo;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_kernel::Change;
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::dispatch::{StoppedBy, Stopper, WorkDispatched, WorkStopped};
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind};
use janus_model::run::origin::NewGoal;
use janus_model::session::number;
use janus_model::tools::common::{Addressee, DispatchArgs, SendArgs, StopArgs};
use janus_model::who::Who;
use janus_model::worktrees::Checkout;
use janus_session::ends::last_told;
use janus_session::watch::LOOP_REPEAT;
use janus_session::{SendTo, Steer, row_title};
use serde_json::json;
use std::path::Path;

/// `row` by its title and id.
pub(super) fn named(row: &RecordRow, l: Lang) -> String {
    tr!(l, "「{}」（{}）", "“{}” ({})", row_title(row, l), row.id)
}

impl Solos {
    /// `dispatch`: a new piece of work, in the project of whoever hands it out; what they read of it.
    // @project-doc docs/domains/20261120-chats.md#dispatching
    pub(super) async fn dispatch_work(&self, solo: &Solo, by: &Hands, args: DispatchArgs) -> Result<String> {
        let l = by.lang;
        let goal = args.goal.trim();
        if goal.is_empty() {
            bail!(l.pick("goal 不能为空", "goal must be given"));
        }
        let project = self.library.project(&by.project)?;
        if let Some(there) = args.project.as_deref().map(str::trim).filter(|p| !p.is_empty())
            && there != project.id
            && there != project.name
        {
            bail!(tr!(
                l,
                "没有派出去：你只在项目「{}」里派活。要改「{there}」，请用户到那个项目里说，或者让管家转交。",
                "Not handed out: you hand work out in the project “{}” alone. For “{there}”, ask the user to say it in that project, or to have their steward pass it on.",
                project.name
            ));
        }
        let Some(to) = args.to.as_deref().map(str::trim).filter(|to| !to.is_empty()) else {
            bail!(tr!(
                l,
                "没有派出去：没写 to。项目里默认接活的就是你自己，写明交给谁。可以派给：\n{}",
                "Not handed out: `to` was left out, and whoever takes on work here by default is you. Say who it goes to. Who there is:\n{}",
                self.library.roster(l)
            ));
        };
        let _one = self.dispatching.handing.lock().await;
        let who = self.library.who_for_work(to, l).context(l.pick("没有派出去", "Not handed out"))?;
        self.folder_free(by, "")?;
        let id = match who.one() {
            Some(one) => {
                let start = NewChat { who: one, project: project.id, ..NewChat::default() };
                self.open_for_work(start, by.origin(), goal)?
            }
            None => {
                let (who, goal, origin) = (who.clone(), goal.to_string(), by.goal_origin());
                self.runs.enqueue(NewGoal { project: project.id, who, goal, origin, ..NewGoal::default() }).await?
            }
        };
        let row = self.k.db.record(&id)?.context("没有这个记录")?;
        let owner = row.kind.owner();
        let (name, title) = (self.library.who_does(&row, l)?, row_title(&row, l));
        let line = joined_zh(&[&format!("把「{title}」派给"), &name]);
        self.sessions.emit(
            solo,
            ev(EventKind::WorkDispatched, Actor::Lead, line).data(json!(WorkDispatched { id: id.clone(), owner })),
        );
        if let Some(of) = &by.of_loop {
            let _ = self.k.changes.send(Change::Loop(of.clone()));
        }
        let to = match who {
            Who::Preset(_) | Who::Team(_) => tr!(l, "团队「{name}」", "the team “{name}”"),
            Who::Agent(_) | Who::Employee(_) => tr!(l, " Agent「{name}」", "the Agent “{name}”"),
        };
        let mut told = tr!(
            l,
            "派出去了：{id}，在项目「{}」，交给{to}。停下时结果会送来。",
            "Handed out: {id}, in the project “{}”, to {to}. What came of it is sent to you when it stops.",
            project.name
        );
        if owner == LogOwner::Solo {
            told.push_str(&self.begin_work(by, &row, goal).await);
        }
        Ok(told)
    }

    /// Send `goal` to the chat `row` just opened for it. The work is there whether or not it gets there, so
    /// what goes wrong is said beside its id: told only of an error, whoever handed it out would do so again.
    pub(crate) async fn begin_work(&self, by: &Hands, row: &RecordRow, goal: &str) -> String {
        let Err(err) = self.pass_to_chat(&row.id, by.as_who(), goal).await else { return String::new() };
        tr!(
            by.lang,
            "\n但 goal 没有送到：{err:#}。不要另派一件：用 status 看它现在怎样，能接着做就用 send 把 goal 再发给它一次；还是不行就告诉用户。",
            "\nBut goal did not get there: {err:#}. Do not hand it out anew: see how it stands with status, and if it can go on, send it goal again with send; if that fails too, tell the user."
        )
    }

    /// `send`: an answer to what a piece of work asked, or more for the work itself. An answer counts for no
    /// going back and forth: whoever asked waits for it.
    pub(super) async fn send_to_work(&self, by: &Hands, args: SendArgs) -> Result<String> {
        let l = by.lang;
        let words = args.text.trim();
        if words.is_empty() {
            bail!(l.pick("text 不能为空", "text must be given"));
        }
        let id = match args.addressee() {
            Addressee::Request(n) => return self.answer_numbered(&by.place, n, words, l).await,
            Addressee::Work(id) => id,
        };
        let _one = self.dispatching.handing.lock().await;
        let row = self.work_of(by, id)?;
        if row.status == RecordStatus::Cancelled {
            let stopped = self.k.db.events_of(id, EventKind::RunCancelled, 0)?.pop();
            bail!(stopped_for_good(stopped.and_then(|e| Stopper::of(e.data.as_ref()?)).as_ref(), l));
        }
        if self.goes_in_circles(by, &row)? {
            let tell = match by.of_loop {
                Some(_) => l.pick(
                    "停下来，用 ask 把卡在哪里、有哪些选择告诉用户",
                    "Stop, and tell the user with ask where it is stuck and what the choices are",
                ),
                None => l.pick(
                    "停下来，把卡在哪里、有哪些选择告诉用户",
                    "Stop, and tell the user where it is stuck and what the choices are",
                ),
            };
            bail!(tr!(
                l,
                "没有发：这件事已经来回 {LOOP_REPEAT} 次，没有新的改动。{tell}；用户说了话之后可以再发。",
                "Not sent: this went back and forth {LOOP_REPEAT} times with nothing new changed. {tell}; you can send again once they have said something."
            ));
        }
        self.folder_free(by, id)?;
        let left = match row.kind {
            RecordKind::Solo(_) => self.pass_to_chat(id, by.as_who(), words).await? == Passed::Left,
            RecordKind::Goal => {
                self.runs.tell_from_dispatcher(id, by.as_who(), words).await?;
                false
            }
        };
        let mut told = tr!(l, "发给{}了。", "Sent to {}.", named(&row, l));
        let open = self.sessions.first_with(Some(&by.place))?.into_iter().find(|q| q.run == id);
        if let Some(n) = open.map(|q| self.k.db.number_of(&by.place, id, &q.key)).transpose()?.flatten() {
            let n = number::named(n);
            told.push_str(&tr!(
                l,
                "它问你的 {n} 还没回答：to 写 {n} 才算回答。",
                " What it asked you, {n}, is still open: only `to` {n} answers it."
            ));
        }
        if left {
            told.push_str(l.pick(
                "它的 Agent 额度用完了，在等用户决定怎么接着做；你说的留在那里，接着做时它会读到。",
                " Its Agent is out of quota and it waits for the user to say how it goes on; what you said is left there and read then.",
            ));
        }
        Ok(told)
    }

    /// `stop`: an Agent's turn ends; so does a team's run, or its round once it delivered.
    pub(super) async fn stop_work(&self, solo: &Solo, by: &Hands, args: StopArgs) -> Result<String> {
        let l = by.lang;
        let row = self.work_of(by, args.id.trim())?;
        let id = row.id.as_str();
        if self.k.db.taken_over(id)? {
            bail!(l.pick(
                "没有停：用户已经接手了这件活，由用户自己停",
                "Not stopped: the user took this work over; it is theirs to stop"
            ));
        }
        let reason = args.reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
        let stopper = by.as_who().stops(reason.clone());
        // Nothing tells whoever stops it of the end meanwhile: it is their own.
        let _telling = self.dispatching.telling.lock().await;
        let after = match row.kind {
            RecordKind::Goal => {
                let delivered = self.k.db.latest_event(id, EventKind::RunDelivered)?.is_some();
                self.runs.stop(id, Some(&stopper)).await?;
                match delivered {
                    true => l.pick(
                        "只停了返工这一轮，交付过的结果不变；还要改，用 send 发给它。",
                        "Only this round of rework stopped, and what it delivered stands; to have more changed, send it that.",
                    ),
                    false => l.pick(
                        "它还没交付，任务就此结束，不能再接；已经改的留在原处。",
                        "It had not delivered, so the run is over for good and cannot go on; what it changed stays where it is.",
                    ),
                }
            }
            // By its log, as its state is told: a turn that is about to begin is not one yet in memory.
            RecordKind::Solo(_) => {
                let live = self.solo(id).filter(|_| matches!(self.end_of_work(&row, l), Ok(None)));
                let live = live.context(l.pick("它现在没有在做", "It is not at work now"))?;
                self.sessions.send_steer(&*live, SendTo::LEAD, Steer::Interrupt(Some(stopper)))?;
                l.pick(
                    "只停了这一轮，已经改的留在原处；之后可以用 send 让它接着做。",
                    "Only this turn stopped, and what it changed stays where it is; send can have it go on later.",
                )
            }
        };
        let stopped = WorkStopped { id: id.into(), until: self.k.db.max_seq(id)?, reason };
        let line = format!("停下「{}」", row_title(&row, Lang::Zh));
        self.sessions.emit(solo, ev(EventKind::WorkStopped, Actor::Lead, line).data(json!(stopped)));
        Ok(tr!(l, "停下了{}。{after}", "Stopped {}. {after}", named(&row, l)))
    }

    /// Record `id`, when `by` handed it out: someone else's is only to be looked at.
    pub(super) fn work_of(&self, by: &Hands, id: &str) -> Result<RecordRow> {
        let l = by.lang;
        let id = id.trim();
        let row = self.k.db.record(id)?;
        if let Some(row) = row.as_ref().filter(|row| by.handed_out(row)) {
            return Ok(row.clone());
        }
        if row.is_some_and(|row| self.others_work(by, &row)) {
            bail!(tr!(
                l,
                "「{id}」不是你派出的，你只能看它的状态：要补充或停下，请用户到那里说，或者让派它的一方去说",
                "You did not hand “{id}” out, so you can only see how it stands: to add to it or stop it, ask the user to say so there, or whoever handed it out"
            ));
        }
        bail!(tr!(
            l,
            "你没有派出过「{id}」，用 status 看有哪些",
            "You handed out no “{id}”; see status for what there is"
        ))
    }

    /// `SoloStarts::folder_taken` for the project of `by`: refused while another piece may still change its
    /// folder.
    fn folder_free(&self, by: &Hands, but: &str) -> Result<()> {
        if let Some(there) = self.folder_taken_by(&by.project, but)? {
            bail!(tr!(
                by.lang,
                "没有派出去：这个文件夹不是 Git 仓库，派出的人直接改里面的文件，一次只能派一件。{there}还没结束，等它结束再派。",
                "Not handed out: this folder is not a Git repository, so whoever works changes its files directly, one piece at a time. {there} is not over yet; wait for it to end."
            ));
        }
        Ok(())
    }

    /// `SoloStarts::folder_taken`.
    pub(crate) fn folder_taken_by(&self, project: &str, but: &str) -> Result<Option<String>> {
        if Checkout::of(Path::new(&self.library.project(project)?.path))?.is_some() {
            return Ok(None);
        }
        let l = self.k.language();
        for row in self.k.db.handed_out_in(project, usize::MAX)? {
            if row.id != but && self.state_of(&row, l)?.goes_on() {
                return Ok(Some(named(&row, l)));
            }
        }
        Ok(None)
    }

    /// `SoloStarts::still_out`.
    pub(crate) fn still_out_of(&self, place: &str) -> Result<Vec<String>> {
        let l = self.k.language();
        let rows = match self.loop_of(place) {
            Some(def) => self.k.db.dispatched_by(&def.id, 0, usize::MAX)?,
            None => self.k.db.dispatched_by_chat(place)?,
        };
        let mut out = vec![];
        for row in rows {
            if self.state_of(&row, l)?.goes_on() && !self.k.db.taken_over(&row.id)? {
                out.push(named(&row, l));
            }
        }
        Ok(out)
    }

    /// Whether `by` told `row` something `LOOP_REPEAT` times over since the person last said something to it
    /// (or answered what it asked), and nothing new was changed there meanwhile.
    fn goes_in_circles(&self, by: &Hands, row: &RecordRow) -> Result<bool> {
        let said = self.k.db.events_of_kinds(&by.place, &[EventKind::UserMessage, EventKind::QuestionAnswered])?;
        let word = said.iter().rfind(|e| e.actor() == Actor::User).map_or(0, |e| e.ts);
        let changed = [EventKind::ChatChanges, EventKind::RunMerged, EventKind::ResultSubmitted];
        let kinds = [&changed[..], &[EventKind::UserMessage]].concat();
        let evs = self.k.db.events_of_kinds(&row.id, &kinds)?;
        let since = evs.iter().rposition(|e: &Event| changed.contains(&e.kind())).map_or(0, |i| i + 1);
        let told = evs[since..].iter().filter(|e| e.ts > word && last_told(std::slice::from_ref(e)).is_some());
        Ok(told.count() >= LOOP_REPEAT as usize)
    }
}

/// Why nothing more is sent to work that was stopped for good, to whoever handed it out: `by` is who stopped it,
/// nobody for the person there. Whether to hand it out anew goes by that.
fn stopped_for_good(by: Option<&Stopper>, l: Lang) -> String {
    let own = matches!(by.map(|s| s.by), Some(StoppedBy::Chat | StoppedBy::Loop));
    let reason = by.and_then(|s| s.reason.as_deref()).filter(|r| !r.is_empty());
    let why = reason.map(|r| tr!(l, "（{r}）", " ({r})")).unwrap_or_default();
    match own {
        true => tr!(
            l,
            "没有发：它已经停止，不能接着做。是你自己停的{why}，还要做就用 dispatch 另派一件",
            "Not sent: it was stopped for good, by you{why}. If it is still to be done, hand it out anew with dispatch"
        ),
        false => tr!(
            l,
            "没有发：它已经停止，不能接着做。是用户停的{why}，用户没让你接着做就不要再派",
            "Not sent: it was stopped for good, by the user{why}. Do not hand it out again unless they ask"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever handed the work out reads who really stopped it: work of its own stopping it may hand out anew,
    /// what the person or their steward stopped only when they ask.
    #[test]
    fn who_stopped_the_work_is_who_did() {
        let by = |by: StoppedBy, reason: Option<&str>| {
            let s = Stopper { by, by_name: "项目主控".into(), reason: reason.map(str::to_string) };
            (stopped_for_good(Some(&s), Lang::Zh), stopped_for_good(Some(&s), Lang::En))
        };
        for own in [StoppedBy::Chat, StoppedBy::Loop] {
            let (zh, en) = by(own, Some("换个做法"));
            assert!(zh.contains("是你自己停的（换个做法）") && !zh.contains("用户"), "{zh}");
            assert!(en.contains("by you (换个做法)") && !en.contains("user"), "{en}");
        }
        let (zh, en) = by(StoppedBy::Steward, None);
        assert_eq!((zh, en), (stopped_for_good(None, Lang::Zh), stopped_for_good(None, Lang::En)));
        assert!(stopped_for_good(None, Lang::Zh).contains("是用户停的，用户没让你接着做就不要再派"));
    }
}
