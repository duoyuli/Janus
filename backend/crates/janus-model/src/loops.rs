//! What the other parts see of a project's Loops (`janus_ports::SoloStarts::loops`): enough to name
//! one, find its project and say whether it sleeps; and why a Loop wakes, which its record says and
//! the views word.

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use crate::who::One;
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A Loop as another part sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopGlance {
    pub id: String,
    pub project: String,
    /// The Solo its session is.
    pub solo: String,
    /// What it is called: the name the person gave it, or the first line of its prompt.
    pub title: String,
    /// Whether the person paused its clock.
    pub paused: bool,
    /// Whether no Loop can work now: the project hub, who does them all, cannot.
    pub stopped: bool,
    /// Whether its session is at work on a wake now.
    pub awake: bool,
    /// When it wakes next by itself (ms); `None` while it only wakes when called.
    pub next: Option<i64>,
}

wire_enum! {
    /// Why a Loop woke (`loop.woke`, `data.reason`).
    pub enum WakeReason {
        /// Its schedule came round.
        Timer = "timer",
        /// A time it asked for came round, in an earlier Janus.
        Chosen = "self",
        /// The person asked it to wake now.
        Manual = "manual",
        /// The person answered its question.
        Answer = "answer",
        /// Something it dispatched came to an end.
        Dispatch = "dispatch",
    }
}

wire_enum! {
    /// What of how the one who watches a Loop works changed since its session was set up: how the
    /// person set them up, and what of the library is theirs.
    pub enum WatcherSetting {
        Agent = "agent",
        Model = "model",
        Effort = "effort",
        /// The permission mode and the other session controls.
        Session = "session",
        /// The digital employee's instructions.
        Instructions = "instructions",
        /// The custom prompt of the Agent it runs on.
        AgentPrompt = "agentPrompt",
        /// The library's skills.
        Skills = "skills",
        /// The library's MCP servers.
        Servers = "servers",
    }
}

impl WatcherSetting {
    fn words(self, l: Lang) -> &'static str {
        match self {
            WatcherSetting::Agent => "Agent",
            WatcherSetting::Model => l.pick("模型", "model"),
            WatcherSetting::Effort => l.pick("推理强度", "effort"),
            WatcherSetting::Session => l.pick("权限和会话选项", "permissions and session options"),
            WatcherSetting::Instructions => l.pick("指令", "instructions"),
            WatcherSetting::AgentPrompt => l.pick("Agent 的自定义提示词", "Agent's custom prompt"),
            WatcherSetting::Skills => l.pick("Skill", "skills"),
            WatcherSetting::Servers => l.pick("MCP 服务器", "MCP servers"),
        }
    }

    /// Whether it comes from the library, not from how the person set them up.
    fn of_library(self) -> bool {
        matches!(self, WatcherSetting::Skills | WatcherSetting::Servers)
    }

    /// That these changed for `name`, as a session's line begins.
    fn changed(settings: &[WatcherSetting], name: &str, l: Lang) -> String {
        let (library, own): (Vec<_>, Vec<_>) = settings.iter().partition(|s| s.of_library());
        let list = |s: Vec<&WatcherSetting>| s.iter().map(|s| s.words(l)).collect::<Vec<_>>().join(l.list_sep());
        let (own, library) = (list(own), list(library));
        let set = tr!(
            l,
            "{}（{own}）",
            "{} ({own})",
            l.pick(&joined_zh(&[name, "的设置改过"]), &format!("{name}'s settings changed"))
        );
        match (own.is_empty(), library.is_empty()) {
            (false, true) => set,
            (true, _) => {
                tr!(
                    l,
                    "{}（{library}）",
                    "{} ({library})",
                    l.pick(&joined_zh(&["资源库里给", name, "用的变了"]), &format!("The library changed for {name}"))
                )
            }
            (false, false) => {
                tr!(l, "{set}，资源库里给这位用的也变了（{library}）", "{set}, and so did the library ({library})")
            }
        }
    }
}

/// Why a Loop's next session is a new one (`loop.handed_over`, `data.why`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HandedOverFor {
    /// Someone else watches.
    Watcher,
    /// How it hands work out changed: before, when the person set who gets what it finds; and once, when
    /// Loops came to hand it out as the project hub does.
    Dispatches,
    /// The one who watches was set up another way, or has other things from the library.
    Settings(Vec<WatcherSetting>),
}

/// A Loop's next session is a new one, told what was said before (`loop.handed_over`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandedOver {
    /// Who watches, and what they are called.
    pub by: One,
    pub name: String,
    pub why: HandedOverFor,
}

impl HandedOver {
    pub fn text(&self, l: Lang) -> String {
        let name = &self.name;
        match &self.why {
            HandedOverFor::Watcher => tr!(
                l,
                "{}，用新的会话，带上之前的对话",
                "{} from now on, in a new session told what was said before",
                l.pick(&joined_zh(&["改由", name, "值班"]), &format!("{name} watches"))
            ),
            HandedOverFor::Dispatches => l
                .pick(
                    "改了怎么派活，用新的会话，带上之前的对话",
                    "How it hands work out changed: a new session, told what was said before",
                )
                .into(),
            HandedOverFor::Settings(changed) => {
                let changed = WatcherSetting::changed(changed, name, l);
                tr!(l, "{changed}，用新的会话，带上之前的对话", "{changed}: a new session, told what was said before")
            }
        }
    }

    pub fn event(&self) -> Ev {
        let who = match self.why {
            HandedOverFor::Watcher | HandedOverFor::Dispatches => Actor::User,
            HandedOverFor::Settings(_) => Actor::Janus,
        };
        ev(EventKind::LoopHandedOver, who, self.text(Lang::Zh)).data(json!(self))
    }
}

/// The one who watches a Loop was set to another model or effort, or has other things from the
/// library, which its session goes on with (`loop.retuned`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Retuned {
    pub by: One,
    pub name: String,
    pub changed: Vec<WatcherSetting>,
}

impl Retuned {
    pub fn text(&self, l: Lang) -> String {
        let changed = WatcherSetting::changed(&self.changed, &self.name, l);
        tr!(l, "{changed}，接着原来的会话用新的", "{changed}: the same session goes on with them")
    }

    pub fn event(&self) -> Ev {
        ev(EventKind::LoopRetuned, Actor::Janus, self.text(Lang::Zh)).data(json!(self))
    }
}

impl WakeReason {
    /// Whether the person woke it (asked, answered), not its clock or its runs: it then wakes even
    /// while paused, and waits for a seat as the person.
    pub fn by_person(self) -> bool {
        match self {
            WakeReason::Manual | WakeReason::Answer => true,
            WakeReason::Timer | WakeReason::Chosen | WakeReason::Dispatch => false,
        }
    }

    /// One wake for two that came while it was awake or in line: the person's goes before the rest,
    /// so a timer that comes after an answer does not leave a paused Loop asleep; what came back
    /// before its clock's, so a schedule changed meanwhile takes only the time with it; otherwise
    /// the first.
    pub fn merge(pending: Option<WakeReason>, new: WakeReason) -> WakeReason {
        let rank = |r: WakeReason| (r.by_person(), r == WakeReason::Dispatch);
        pending.filter(|&first| rank(first) >= rank(new)).unwrap_or(new)
    }

    /// Why it woke, in words.
    pub fn words(self, lang: Lang) -> &'static str {
        match self {
            WakeReason::Timer => lang.pick("按时间表", "on schedule"),
            WakeReason::Chosen => lang.pick("它约的时间到了", "at the time it asked for"),
            WakeReason::Manual => lang.pick("你让它开工", "you woke it"),
            WakeReason::Answer => lang.pick("你回答了它的问题", "you answered its question"),
            WakeReason::Dispatch => lang.pick("派出的事有了结果", "something it dispatched came to an end"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wakes that come while it is awake are one: the person's is kept over a timer that comes
    /// after it (a paused Loop would not wake for the timer), the first is kept otherwise.
    #[test]
    fn a_wake_the_person_caused_is_not_lost_behind_a_timer() {
        use WakeReason::*;
        assert_eq!(WakeReason::merge(None, Timer), Timer);
        assert_eq!(WakeReason::merge(Some(Answer), Timer), Answer);
        assert_eq!(WakeReason::merge(Some(Answer), Dispatch), Answer);
        assert_eq!(WakeReason::merge(Some(Timer), Manual), Manual);
        assert_eq!(WakeReason::merge(Some(Manual), Answer), Manual);
        assert_eq!(WakeReason::merge(Some(Chosen), Timer), Chosen);
        assert_eq!(WakeReason::merge(Some(Timer), Dispatch), Dispatch);
        assert_eq!(WakeReason::merge(Some(Dispatch), Timer), Dispatch);
    }
}
