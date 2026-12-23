//! What was said in a run, as a consolidation is told it and the follow-up after it names it: who
//! said it (`Speaker`), to whom (`SaidTo`) and what (`Said`). Which events it is read from is the
//! project memory's (`janus-solos`, `memory::said`).

use janus_base::lang::Lang;
use janus_base::tr;

/// Who said something in a run.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Speaker {
    /// The person's own words (what they pasted in too).
    Person,
    /// The person, turning down a request for approval: what was asked.
    Denied,
    /// The lead, asking for a subtask to be done again.
    Rework,
    /// Whoever found something wrong with the work.
    Issue,
}

impl Speaker {
    /// Whether it is the person's: their words, or a request they turned down.
    pub fn person(self) -> bool {
        matches!(self, Speaker::Person | Speaker::Denied)
    }
}

/// Whom something said in a run was for: the run's digital employee it went to (its name in the
/// run, none when the run's members do not say; whether it led the run) and the subtask it was
/// about.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SaidTo {
    pub name: String,
    pub lead: bool,
    pub subtask: Option<String>,
}

impl SaidTo {
    /// Whom, in words: 「马化腾（子任务 T2）」, 「李雷（负责人）」, 「子任务 T2」.
    pub fn words(&self, lang: Lang) -> String {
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
pub struct Said {
    pub who: Speaker,
    pub to: Option<SaidTo>,
    pub text: String,
}

impl Said {
    /// Who said it and to whom, as a consolidation's prompt and a follow-up put it before what
    /// was said.
    pub fn label(&self, lang: Lang) -> String {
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
            (Speaker::Issue, None) => lang.pick("发现的问题", "An issue found").into(),
            (Speaker::Issue, Some(to)) => tr!(lang, "{to}的成果里发现的问题", "An issue found in the work of {to}"),
        }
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
        assert_eq!(said(Speaker::Person, to("马化腾", false, Some("T2"))), "用户对 马化腾（子任务 T2）说");
        assert_eq!(said(Speaker::Person, to("李雷", true, None)), "用户对 李雷（负责人）说");
        assert_eq!(said(Speaker::Person, to("", false, Some("T2"))), "用户对 子任务 T2 说");
        assert_eq!(said(Speaker::Person, None), "用户说");
        assert_eq!(said(Speaker::Rework, to("", false, Some("T1"))), "负责人要求 子任务 T1 返工");
        assert_eq!(said(Speaker::Issue, to("Bob", false, None)), "Bob 的成果里发现的问题");
        assert_eq!(said(Speaker::Denied, to("马化腾", false, None)), "用户拒绝了 马化腾的请求");
        assert_eq!(said(Speaker::Rework, to("马化腾", false, Some("T2"))), "负责人要求 马化腾（子任务 T2）返工");
        assert_eq!(said(Speaker::Issue, to("马化腾", false, Some("T2"))), "马化腾（子任务 T2）的成果里发现的问题");
        assert_eq!(
            (said(Speaker::Rework, None), said(Speaker::Issue, None)),
            ("负责人要求返工".into(), "发现的问题".into())
        );
        let en = Said { who: Speaker::Person, to: to("Zhang", false, Some("T2")), text: String::new() };
        assert_eq!(en.label(Lang::En), "The person said to Zhang (subtask T2)");
        assert!(Speaker::Denied.person() && !Speaker::Rework.person());
    }
}
