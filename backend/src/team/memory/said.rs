//! What was said in a delivered run that its memories may have missed, as a consolidation is told
//! it and the follow-up it leaves names it: the person's messages and answers, the requests they
//! turned down, the lead's rework and the checks that did not pass, each with who said it and to
//! whom (the run's digital employee, and the subtask it was about).

use super::*;
use crate::engine::session::RecordSnapshot;
use janus_kernel::records::RecordsDb;
use janus_model::record::log::Event;

/// How much of what was said in one run is told, and of one thing said, in characters.
const SAID_MAX: usize = 1500;
const SAID_ITEM_MAX: usize = 300;

/// Who said something in a run.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Speaker {
    /// The person's own words (what they pasted in too).
    Person,
    /// The person, turning down a request for approval: what was asked.
    Denied,
    /// The lead, asking for a subtask to be done again.
    Rework,
    /// Janus's check of a subtask's acceptance criteria.
    Check,
}

impl Speaker {
    /// Whether it is the person's: their words, or a request they turned down.
    pub(crate) fn person(self) -> bool {
        matches!(self, Speaker::Person | Speaker::Denied)
    }
}

/// Whom something said in a run was for: the run's digital employee it went to (its name in the
/// run, none when the run's members do not say; whether it led the run) and the subtask it was
/// about.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct SaidTo {
    pub(crate) name: String,
    pub(crate) lead: bool,
    pub(crate) subtask: Option<String>,
}

impl SaidTo {
    /// Whom, in words: 「张小龙（子任务 T2）」, 「李雷（负责人）」, 「子任务 T2」.
    fn words(&self, lang: Lang) -> String {
        let name = &self.name;
        match (&self.subtask, name.is_empty()) {
            (Some(t), true) => tr!(lang, "子任务 {t}", "subtask {t}"),
            (Some(t), false) => tr!(lang, "{name}（子任务 {t}）", "{name} (subtask {t})"),
            (None, false) if self.lead => tr!(lang, "{name}（负责人）", "{name} (the lead)"),
            (None, _) => name.clone(),
        }
    }
}

/// One thing said in a run: who, to whom (none when nobody in particular, or the run does not say
/// who), and what.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Said {
    pub(crate) who: Speaker,
    pub(crate) to: Option<SaidTo>,
    pub(crate) text: String,
}

impl Said {
    /// Who said it and to whom, as a consolidation's prompt and a follow-up put it before what
    /// was said.
    pub(crate) fn label(&self, lang: Lang) -> String {
        // Words that end in a letter or digit are set off from the Chinese after them.
        let to = self.to.as_ref().map(|t| t.words(lang)).filter(|w| !w.is_empty()).map(|w| {
            let gap = lang == Lang::Zh && w.ends_with(|c: char| c.is_ascii_alphanumeric());
            if gap { format!("{w} ") } else { w }
        });
        match (self.who, to) {
            (Speaker::Person, None) => lang.pick("用户说", "The person said").into(),
            (Speaker::Person, Some(to)) => tr!(lang, "用户对 {to}说", "The person said to {to}"),
            (Speaker::Denied, None) => lang.pick("用户拒绝了一个请求", "The person turned down a request").into(),
            (Speaker::Denied, Some(to)) => {
                tr!(lang, "用户拒绝了 {to}的请求", "The person turned down a request of {to}")
            }
            (Speaker::Rework, None) => lang.pick("负责人要求返工", "The lead asked for rework").into(),
            (Speaker::Rework, Some(to)) => tr!(lang, "负责人要求 {to}返工", "The lead asked {to} for rework"),
            (Speaker::Check, None) => lang.pick("核对没通过", "A check failed").into(),
            (Speaker::Check, Some(to)) => tr!(lang, "{to}的核对没通过", "A check of {to} failed"),
        }
    }
}

/// The events `said_in` reads: what was said, and who each subtask went to.
const SAID_EVENTS: &[EventKind] = &[
    EventKind::UserMessage,
    EventKind::QuestionAnswered,
    EventKind::InputAnswered,
    EventKind::ApprovalRequested,
    EventKind::ApprovalDenied,
    EventKind::SubtaskReopened,
    EventKind::VerificationFailed,
    EventKind::SubtaskAssigned,
    EventKind::AttemptStarted,
];

impl App {
    /// What was said in a delivered run that its memories may have missed, oldest first: the
    /// person's messages and answers (not the one that repeats the goal), the requests they turned
    /// down (what was asked), the lead's instructions for rework, and the checks that did not pass.
    /// Each says whom it was for: the subtask it was about and the member that subtask went to
    /// then, else the member it was sent to, by their names in the run's members. Only what
    /// `keep` keeps of who said it, up to `SAID_MAX` characters of that.
    pub(crate) fn said_in(&self, run_id: &str, keep: fn(Speaker) -> bool) -> Vec<Said> {
        let events = janus_base::config::logged(
            self.k.db.events_of_kinds(run_id, SAID_EVENTS),
            "reading what was said in a run",
        )
        .unwrap_or_default();
        let row = self.k.db.record(run_id).ok().flatten();
        let goal = row.as_ref().map(|r| r.goal.trim().to_string()).unwrap_or_default();
        let members =
            row.and_then(|r| RecordSnapshot::of(&r.snapshot).ok()).map(|s| s.members().to_vec()).unwrap_or_default();
        let text = |d: &Value, k: &str| d[k].as_str().unwrap_or_default().trim().to_string();
        // Who each subtask went to, as it was when something was said about it.
        let mut assignee: HashMap<String, String> = HashMap::new();
        // What each request for approval asked, by its key.
        let mut asked: HashMap<String, String> = HashMap::new();
        let to = |e: &Event, assignee: &HashMap<String, String>| -> Option<SaidTo> {
            let subtask = e.subtask.clone().filter(|t| !t.is_empty());
            let member = subtask.as_ref().and_then(|t| assignee.get(t).cloned()).or_else(|| e.to.clone());
            let member = match member.as_deref().map(Actor::of) {
                Some(Actor::Lead) => members.iter().find(|m| m.lead),
                Some(Actor::Member(id)) => members.iter().find(|m| m.id == id),
                _ => None,
            };
            let (name, lead) = member.map_or((String::new(), false), |m| (m.name.clone(), m.lead));
            (!name.is_empty() || subtask.is_some()).then_some(SaidTo { name, lead, subtask })
        };
        let mut said: Vec<Said> = vec![];
        for e in &events {
            let d = e.data.clone().unwrap_or_default();
            let by_user = e.actor() == Actor::User;
            let (who, t) = match e.kind() {
                EventKind::SubtaskAssigned | EventKind::AttemptStarted => {
                    if let (Some(t), Some(m)) = (&e.subtask, &e.to) {
                        let first = e.kind() == EventKind::AttemptStarted;
                        if !first || !assignee.contains_key(t) {
                            assignee.insert(t.clone(), m.clone());
                        }
                    }
                    continue;
                }
                EventKind::ApprovalRequested => {
                    let what = Some(text(&d, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| e.text.clone());
                    asked.insert(text(&d, "key"), what);
                    continue;
                }
                EventKind::UserMessage if by_user => {
                    let t = text(&d, "text");
                    if t == goal {
                        continue;
                    }
                    (Speaker::Person, t)
                }
                EventKind::QuestionAnswered | EventKind::InputAnswered if by_user => {
                    (Speaker::Person, Some(text(&d, "answer")).filter(|t| !t.is_empty()).unwrap_or(e.text.clone()))
                }
                EventKind::ApprovalDenied if by_user => {
                    (Speaker::Denied, asked.get(&text(&d, "key")).cloned().unwrap_or(e.text.clone()))
                }
                EventKind::SubtaskReopened if e.actor() == Actor::Lead => {
                    (Speaker::Rework, Some(text(&d, "description")).filter(|t| !t.is_empty()).unwrap_or(e.text.clone()))
                }
                EventKind::VerificationFailed => {
                    let failures: Vec<&str> = d["failures"]
                        .as_array()
                        .map(|f| f.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    (Speaker::Check, if failures.is_empty() { e.text.clone() } else { failures.join("; ") })
                }
                _ => continue,
            };
            said.push(Said { who, to: to(e, &assignee), text: t });
        }
        let mut left = SAID_MAX;
        let mut out = vec![];
        for mut s in said.into_iter().filter(|s| keep(s.who) && !s.text.is_empty()) {
            s.text = clip(&s.text.split_whitespace().collect::<Vec<_>>().join(" "), SAID_ITEM_MAX.min(left));
            left = left.saturating_sub(s.text.chars().count());
            out.push(s);
            if left == 0 {
                break;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(who: Speaker, to: Option<SaidTo>) -> String {
        Said { who, to, text: String::new() }.label(Lang::Zh)
    }

    /// Whom something was said to is named when the run says it, and left out when it does not.
    #[test]
    fn what_was_said_names_whom_it_was_for() {
        let to = |name: &str, lead: bool, subtask: Option<&str>| {
            Some(SaidTo { name: name.into(), lead, subtask: subtask.map(str::to_owned) })
        };
        assert_eq!(said(Speaker::Person, to("张小龙", false, Some("T2"))), "用户对 张小龙（子任务 T2）说");
        assert_eq!(said(Speaker::Person, to("李雷", true, None)), "用户对 李雷（负责人）说");
        assert_eq!(said(Speaker::Person, to("", false, Some("T2"))), "用户对 子任务 T2 说");
        assert_eq!(said(Speaker::Person, None), "用户说");
        assert_eq!(said(Speaker::Rework, to("", false, Some("T1"))), "负责人要求 子任务 T1 返工");
        assert_eq!(said(Speaker::Check, to("Bob", false, None)), "Bob 的核对没通过");
        assert_eq!(said(Speaker::Denied, to("张小龙", false, None)), "用户拒绝了 张小龙的请求");
        assert_eq!(said(Speaker::Rework, to("张小龙", false, Some("T2"))), "负责人要求 张小龙（子任务 T2）返工");
        assert_eq!(said(Speaker::Check, to("张小龙", false, Some("T2"))), "张小龙（子任务 T2）的核对没通过");
        assert_eq!(
            (said(Speaker::Rework, None), said(Speaker::Check, None)),
            ("负责人要求返工".into(), "核对没通过".into())
        );
        let en = Said { who: Speaker::Person, to: to("Zhang", false, Some("T2")), text: String::new() };
        assert_eq!(en.label(Lang::En), "The person said to Zhang (subtask T2)");
        assert!(Speaker::Denied.person() && !Speaker::Rework.person());
    }
}
