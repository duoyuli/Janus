//! 「开始使用 Janus」 (Get Started): the few steps from a new Janus to the first result the person
//! sees, as the sidebar and the first page list them. Whether a step is done follows from what is
//! there now, however it came to be; only whether the list shows is stored (`Shown`). It goes on its
//! own once everything is done, or when the person closes it, and Help brings it back.

use crate::Holding;
use crate::inbox::marks::{InboxMark, InboxMarksDb};
use anyhow::Result;
use janus_agents::kinds::{AgentKind, Joined, names};
use janus_agents::{AgentPhase, AgentView};
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use janus_kernel::records::{RecordHead, RecordsDb};
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_store::{AppSetting, ConfigKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

wire_enum! {
    /// Whether the list shows.
    #[derive(Default)]
    enum Shown {
        /// Until every step is done.
        #[default]
        Auto = "auto",
        /// Every step was done, or the person closed it. Kept, because deleting what was done would
        /// bring the steps back.
        Closed = "closed",
        /// The person asked for it with every step done already: until they close it.
        Kept = "kept",
    }
}

/// The one row that says so; none means `Auto`.
#[derive(Serialize, Deserialize, Default)]
struct Setting {
    shown: Shown,
}

impl AppSetting for Setting {
    const KIND: ConfigKind = ConfigKind::GetStarted;
}

/// Which step one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GetStartedStep {
    Agent,
    Project,
    Task,
    Result,
}

/// The page a step is taken on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "to", rename_all = "camelCase")]
pub enum Go {
    /// Settings › Agent.
    Agents,
    NewProject,
    /// Say what to do in this project.
    Start {
        project: String,
    },
    Record {
        owner: LogOwner,
        id: String,
    },
}

/// One step, as the apps show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GetStartedProgress {
    pub id: GetStartedStep,
    pub title: &'static str,
    /// What it is about, or how far it is, in a sentence; `None` once done.
    pub note: Option<String>,
    pub done: bool,
    /// The first that is not done.
    pub next: bool,
    /// Where it is taken; `None` once done, or while an earlier step has to come first.
    pub go: Option<Go>,
}

/// The list, in the order the steps are taken.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GetStarted {
    pub title: &'static str,
    /// How many are done, of how many.
    pub count: String,
    pub steps: Vec<GetStartedProgress>,
}

/// How far the work given in a project is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    Working,
    /// Delivered, and the person has not looked yet.
    ToSee,
    /// It ended without a result.
    Stopped,
}

/// What the steps follow from.
struct Facts<'a> {
    agents: &'a [AgentView],
    /// The newest project.
    project: Option<&'a str>,
    /// The work to look at, and how far it is; `None` when none was given in a project.
    work: Option<(&'a RecordHead, Progress)>,
    /// The person has seen a result.
    seen: bool,
}

impl Holding {
    /// The list as the sidebar shows it; `None` while it does not. `projects` are the ids of the
    /// projects, the oldest first, `heads` every goal and chat, the newest first, and `busy` the
    /// records whose agents are at work. The first read with everything done closes it for good.
    pub(crate) fn get_started(
        &self,
        projects: &[&str],
        heads: &[RecordHead],
        busy: &HashSet<String>,
        lang: Lang,
    ) -> Result<Option<GetStarted>> {
        let shown = self.k.db.app_setting::<Setting>()?.shown;
        if shown == Shown::Closed {
            return Ok(None);
        }
        let agents = self.agents.agents()?;
        let given = given_in(projects, heads);
        let seen = self.result_seen(&given, busy)?;
        if seen && shown == Shown::Auto {
            self.show_get_started(Shown::Closed)?;
            return Ok(None);
        }
        let work = given.iter().copied().map(|h| (h, progress(h, busy)));
        let mut work = work.clone().find(|(_, p)| *p == Progress::ToSee).or(work.clone().next());
        // A chat runs on between its turns: one whose last turn the person stopped is not at work.
        if let Some((h, how)) = &mut work
            && h.owner == LogOwner::Solo
            && !busy.contains(&h.id)
            && self.chat_turns(&h.id)?.stopped
        {
            *how = Progress::Stopped;
        }
        let facts = Facts { agents: &agents, project: projects.last().copied(), work, seen };
        Ok(Some(facts.list(lang)))
    }

    /// Whether the person has seen the result of one of `given`: a delivery they looked at (its
    /// inbox entry marked so), or a chat with a turn answered that they did not stop.
    fn result_seen(&self, given: &[&RecordHead], busy: &HashSet<String>) -> Result<bool> {
        let marks = self.k.db.inbox_marks()?;
        for h in given {
            let seen = match h.owner {
                LogOwner::Run if h.status == RecordStatus::Delivered => {
                    let n = self.k.db.events_of_kinds(&h.id, &[EventKind::RunDelivered])?.len();
                    marks.get(&janus_model::inbox::delivered_key(&h.id, n)) == Some(&InboxMark::Ignored)
                }
                LogOwner::Run => false,
                LogOwner::Solo => !busy.contains(&h.id) && self.chat_turns(&h.id)?.answered,
            };
            if seen {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn chat_turns(&self, id: &str) -> Result<ChatTurns> {
        let kinds = [
            EventKind::SessionPrompt,
            EventKind::MemberMessage,
            EventKind::MessageRouted,
            EventKind::SessionInterrupted,
        ];
        Ok(ChatTurns::of(&self.k.db.events_of_kinds(id, &kinds)?))
    }

    /// Close the list, or bring it back: with everything done already it stays until it is closed
    /// again, otherwise until everything is done.
    pub fn open_get_started(&self, open: bool) -> Result<()> {
        if !open {
            return self.show_get_started(Shown::Closed);
        }
        let projects = self.library.projects()?;
        let projects: Vec<&str> = projects.iter().map(|p| p.id.as_str()).collect();
        let heads = self.k.db.record_heads()?;
        let seen = self.result_seen(&given_in(&projects, &heads), &self.at_work().into_iter().collect())?;
        self.show_get_started(if seen { Shown::Kept } else { Shown::Auto })
    }

    fn show_get_started(&self, shown: Shown) -> Result<()> {
        self.k.db.put_app_setting(&Setting { shown }, janus_base::util::now_ms())
    }
}

/// What the turns of a chat came to, its agent not at work.
struct ChatTurns {
    /// The agent answered a turn that the person did not stop.
    answered: bool,
    /// The person stopped the last turn.
    stopped: bool,
}

impl ChatTurns {
    /// From `events`, oldest first. What an agent had said when it was stopped may be written after
    /// the stop, so a stop holds until the next prompt opens a turn.
    fn of(events: &[Event]) -> ChatTurns {
        let (mut answered, mut said, mut stopped) = (false, false, false);
        for e in events {
            let d = e.data.as_ref().unwrap_or(&Value::Null);
            match e.kind() {
                EventKind::SessionPrompt if PromptChannel::of(d).is_some_and(PromptChannel::opens_turn) => {
                    answered |= said && !stopped;
                    (said, stopped) = (false, false);
                }
                EventKind::MemberMessage => said = true,
                EventKind::SessionInterrupted => stopped = true,
                // Stopped for the person's next message to go in at once.
                EventKind::MessageRouted if d["delivery"] == Delivery::Interrupt.as_str() => stopped = true,
                _ => {}
            }
        }
        ChatTurns { answered: answered || (said && !stopped), stopped }
    }
}

/// The work given in one of `projects`, whoever gave it: a temporary chat is none.
fn given_in<'a>(projects: &[&str], heads: &'a [RecordHead]) -> Vec<&'a RecordHead> {
    heads.iter().filter(|h| h.project.as_deref().is_some_and(|id| projects.contains(&id))).collect()
}

/// How far the work of head `h` is, its result not seen.
fn progress(h: &RecordHead, busy: &HashSet<String>) -> Progress {
    match h.status {
        _ if busy.contains(&h.id) => Progress::Working,
        RecordStatus::Delivered => Progress::ToSee,
        RecordStatus::Queued | RecordStatus::Starting | RecordStatus::Running => Progress::Working,
        RecordStatus::Cancelled | RecordStatus::Failed | RecordStatus::Interrupted => Progress::Stopped,
    }
}

impl Facts<'_> {
    fn list(&self, l: Lang) -> GetStarted {
        // A result says an agent worked, though none passes its check now.
        let agent = self.seen || self.agents.iter().any(|a| a.phase == AgentPhase::Ok);
        let step = |id, title, note, done: bool, go: Option<Go>| GetStartedProgress {
            id,
            title,
            note: (!done).then_some(note),
            done,
            next: false,
            go: go.filter(|_| !done),
        };
        let mut steps = vec![
            step(
                GetStartedStep::Agent,
                l.pick("接入一个 Agent", "Connect an Agent"),
                self.agent_note(l),
                agent,
                Some(Go::Agents),
            ),
            step(
                GetStartedStep::Project,
                l.pick("打开一个项目", "Open a Project"),
                l.pick(
                    "选你电脑上的一个文件夹，Agent 在里面干活。",
                    "Pick a folder on your computer. Agents work in it.",
                )
                .into(),
                self.project.is_some(),
                Some(Go::NewProject),
            ),
            step(
                GetStartedStep::Task,
                l.pick("交代第一件事", "Hand Over the First Task"),
                l.pick(
                    "从一件小事开始，比如让它读一遍项目，说说先改哪里。",
                    "Start small: have it read the project and say what to improve first.",
                )
                .into(),
                self.work.is_some(),
                self.project.map(|id| Go::Start { project: id.into() }),
            ),
            step(
                GetStartedStep::Result,
                l.pick("看第一个结果", "See the First Result"),
                self.result_note(l),
                self.seen,
                self.work.map(|(h, _)| Go::Record { owner: h.owner, id: h.id.clone() }),
            ),
        ];
        let (done, all) = (steps.iter().filter(|s| s.done).count(), steps.len());
        if let Some(first) = steps.iter_mut().find(|s| !s.done) {
            first.next = true;
        }
        GetStarted {
            title: l.pick("开始使用 Janus", "Get Started with Janus"),
            count: format!("{done} / {all}"),
            steps,
        }
    }

    fn agent_note(&self, l: Lang) -> String {
        let checking = self.agents.iter().find(|a| a.phase == AgentPhase::Checking);
        match checking.or(self.agents.first()) {
            Some(a) => {
                let (name, lacks) = (&a.agent.name, a.phase.lacks(l).unwrap_or_default());
                let then = match a.phase {
                    AgentPhase::Checking => return tr!(l, "正在检查「{name}」。", "Checking “{name}”."),
                    AgentPhase::Unchecked => l.pick("点开检查一下", "Open it to check it"),
                    AgentPhase::LoggingIn | AgentPhase::LoggedOut => l.pick("点开登录", "Open it to sign in"),
                    AgentPhase::Error | AgentPhase::Ok => l.pick("点开看原因", "Open it to see why"),
                };
                tr!(l, "「{name}」{lacks}，{then}。", "“{name}” {lacks}. {then}.")
            }
            None => {
                let such = names(AgentKind::leads().take(2), l, Joined::Or);
                tr!(l, "干活的是你自己的 {such} 这样的 Agent。", "Your own Agents, such as {such}, do the work.")
            }
        }
    }

    fn result_note(&self, l: Lang) -> String {
        match self.work.map(|(_, p)| p) {
            None => l.pick("做完后会出现在收件箱。", "It shows up in the inbox when it's ready."),
            Some(Progress::Working) => l.pick("正在做，点开看进展。", "In progress. Open it to follow along."),
            Some(Progress::ToSee) => l.pick("已经交付，点开看结果。", "Delivered. Open it to see the result."),
            Some(Progress::Stopped) => {
                l.pick("上一件没做完，点开看原因。", "The last one stopped before it was done. Open it to see why.")
            }
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::testkit::test_view;
    use janus_model::record::Actor;
    use janus_model::record::log::ev;
    use serde_json::json;

    fn head(id: &str, status: RecordStatus) -> RecordHead {
        RecordHead { id: id.into(), owner: LogOwner::Run, project: Some("p".into()), status, chat_id: None }
    }

    /// Each step in turn is the next one, and says where it is taken.
    #[test]
    fn the_steps_follow_from_what_is_there() {
        let claude = |phase| vec![test_view("c", "claude", phase, json!({ "name": "Claude" }))];
        let list = |agents: &[AgentView], project, work, seen| Facts { agents, project, work, seen }.list(Lang::Zh);
        let next =
            |g: &GetStarted| g.steps.iter().find(|s| s.next).map(|s| (s.id, s.note.clone().unwrap(), s.go.clone()));

        let new = list(&[], None, None, false);
        assert_eq!(new.count, "0 / 4");
        assert_eq!(new.steps.iter().filter(|s| s.next).count(), 1);
        assert_eq!(next(&new).unwrap().0, GetStartedStep::Agent);
        assert_eq!((&new.steps[2].go, &new.steps[3].go), (&None, &None), "nothing to start in, nothing to look at");
        for (phase, says) in [
            (AgentPhase::Error, "「Claude」还没通过检查，点开看原因。"),
            (AgentPhase::Checking, "正在检查「Claude」。"),
            (AgentPhase::Unchecked, "「Claude」还没检查过，点开检查一下。"),
            (AgentPhase::LoggedOut, "「Claude」还没登录，点开登录。"),
            (AgentPhase::LoggingIn, "「Claude」正在等待登录，点开登录。"),
        ] {
            let (id, note, go) = next(&list(&claude(phase), None, None, false)).unwrap();
            assert!(id == GetStartedStep::Agent && note == says && go == Some(Go::Agents), "{note}");
        }

        let ok = claude(AgentPhase::Ok);
        assert_eq!(next(&list(&ok, None, None, false)).unwrap().2, Some(Go::NewProject));
        let opened = list(&ok, Some("p"), None, false);
        assert_eq!(next(&opened).unwrap().2, Some(Go::Start { project: "p".into() }));
        assert_eq!((opened.count.as_str(), &opened.steps[0].go), ("2 / 4", &None), "a step done goes nowhere");

        let r = head("r", RecordStatus::Delivered);
        for (at, says) in [(Progress::Working, "正在做"), (Progress::ToSee, "已经交付"), (Progress::Stopped, "没做完")]
        {
            let (id, note, go) = next(&list(&ok, Some("p"), Some((&r, at)), false)).unwrap();
            assert!(id == GetStartedStep::Result && note.contains(says), "{note}");
            assert_eq!(go, Some(Go::Record { owner: LogOwner::Run, id: "r".into() }));
        }

        let done = list(&claude(AgentPhase::Error), Some("p"), Some((&r, Progress::ToSee)), true);
        assert!(done.steps.iter().all(|s| s.done && s.go.is_none() && s.note.is_none() && !s.next), "{done:?}");
        assert_eq!(serde_json::to_value(Go::NewProject).unwrap(), json!({ "to": "newProject" }));
    }

    /// A turn the person stopped is no result, whatever its agent had said, before the stop or
    /// written after it; one answered before or after is.
    #[test]
    fn a_turn_the_person_stopped_is_no_answer() {
        let ev = |kind, data| ev(kind, Actor::Janus, "").data(data).into_event("c", LogOwner::Solo);
        let prompt = || ev(EventKind::SessionPrompt, json!({ "channel": "followup" }));
        let layer = || ev(EventKind::SessionPrompt, json!({ "channel": "about_you" }));
        let says = || ev(EventKind::MemberMessage, json!({ "text": "好" }));
        let stop = || ev(EventKind::SessionInterrupted, json!({ "finish": false }));
        let routed = |how: Delivery| ev(EventKind::MessageRouted, json!({ "delivery": how.as_str() }));
        let of = |events: &[Event]| {
            let t = ChatTurns::of(events);
            (t.answered, t.stopped)
        };
        assert_eq!(of(&[layer(), prompt()]), (false, false));
        assert_eq!(of(&[layer(), prompt(), says()]), (true, false));
        assert_eq!(of(&[prompt(), routed(Delivery::Steer), says()]), (true, false), "put into the turn");
        assert_eq!(of(&[prompt(), says(), stop()]), (false, true));
        assert_eq!(of(&[prompt(), stop(), says()]), (false, true), "written after the stop");
        assert_eq!(of(&[prompt(), says(), routed(Delivery::Interrupt), prompt(), stop()]), (false, true));
        assert_eq!(of(&[prompt(), says(), stop(), prompt(), says()]), (true, false));
        assert_eq!(of(&[prompt(), says(), prompt(), says(), stop()]), (true, true), "the first was answered");
    }

    #[test]
    fn work_that_ended_without_a_result_says_so() {
        let none = HashSet::new();
        let busy = HashSet::from(["r".to_string()]);
        assert_eq!(progress(&head("r", RecordStatus::Failed), &none), Progress::Stopped);
        assert_eq!(progress(&head("r", RecordStatus::Queued), &none), Progress::Working);
        assert_eq!(progress(&head("r", RecordStatus::Delivered), &none), Progress::ToSee);
        assert_eq!(progress(&head("r", RecordStatus::Delivered), &busy), Progress::Working, "at work on it again");
    }
}
