//! What is wrong with a run's work and who said so: one list for the whole run, read from its
//! events. An issue is resolved by a later critique that finds it gone, never deleted: the lead can
//! only say why it leaves one as it is, and the person sees both. Fixed by whoever did the work is not
//! resolved: that it was changed is on record, and that nobody confirmed it (`Issue::reworked`).

use crate::json::texts;
use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::run::critique::Scope;
use crate::run::merge::accepted_issues;
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Something found wrong.
// @project-doc docs/domains/20261031-run_lifecycle.md#issues
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub id: String,
    /// What is wrong, in the words of whoever found it.
    pub what: String,
    /// How to see it for oneself, or what it rests on.
    pub basis: String,
    /// Who found it: a member, the lead or Janus.
    pub by: String,
    /// The subtask whose work it is about, when that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask: Option<String>,
    /// The critique that found it; none for one the lead or an assignee reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critique: Option<String>,
    /// Why the lead leaves it as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
    /// The work was changed because of it, and nobody looked at it since (`Critiques::reworked`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reworked: bool,
    /// The critique that found it gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
    /// The person asked for the result on their branch while it was listed: it holds nothing back
    /// any more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accepted: bool,
}

/// Where an issue stands (`Issue::standing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// A later critique found it gone.
    Resolved,
    /// The person took the work with it.
    Accepted,
    /// Unresolved, and the lead leaves it as it is.
    Declined,
    /// Unresolved as far as anyone confirmed: the work was changed because of it.
    Reworked,
    /// Unresolved.
    Open,
}

impl Issue {
    pub fn standing(&self) -> Standing {
        match self {
            _ if self.resolved.is_some() => Standing::Resolved,
            _ if self.accepted => Standing::Accepted,
            _ if self.declined.is_some() => Standing::Declined,
            _ if self.reworked => Standing::Reworked,
            _ => Standing::Open,
        }
    }

    /// Still wrong, as far as anyone knows, and not accepted as it is.
    pub fn open(&self) -> bool {
        self.resolved.is_none() && !self.accepted
    }

    /// Open, and the lead did not say it stays: somebody is to deal with it.
    pub fn to_fix(&self) -> bool {
        self.open() && self.declined.is_none()
    }

    /// It is about the work of `scope`: the whole run's, or one subtask's.
    pub fn in_scope(&self, scope: Scope<'_>) -> bool {
        scope.is_none() || self.subtask.as_deref() == scope
    }

    /// What is said of one whose standing is `Reworked`.
    pub fn reworked_words(lang: Lang) -> &'static str {
        lang.pick("已经改过，还没有人再确认", "Changed since, and not confirmed by anyone yet")
    }

    /// The issue as an agent reads it: its id, what is wrong and the basis.
    pub fn line(&self, lang: Lang) -> String {
        let Issue { id, what, basis, .. } = self;
        tr!(lang, "- {id}：{what}\n  依据：{basis}", "- {id}: {what}\n  Basis: {basis}")
    }

    /// The same for the lead, with that it was changed when it was.
    pub fn line_for_lead(&self, lang: Lang) -> String {
        let line = self.line(lang);
        match self.standing() {
            Standing::Reworked => format!("{line}\n  {}", Issue::reworked_words(lang)),
            Standing::Resolved | Standing::Accepted | Standing::Declined | Standing::Open => line,
        }
    }
}

/// Every issue of a run, in the order they were found.
#[derive(Clone, Debug, Default)]
pub struct Issues(Vec<Issue>);

impl Issues {
    pub fn of(events: &[Event]) -> Issues {
        let mut all = Issues::default();
        events.iter().for_each(|e| all.read(e));
        all
    }

    /// Take in what `e` says of the list.
    pub fn read(&mut self, e: &Event) {
        let Some(d) = e.data.as_ref() else { return };
        match e.kind() {
            EventKind::IssueRaised => {
                let text = |k: &str| d[k].as_str().map(str::to_owned);
                let (Some(id), Some(what)) = (text("id"), text("what")) else { return };
                self.0.push(Issue {
                    id,
                    what,
                    basis: text("basis").unwrap_or_default(),
                    by: e.actor.clone(),
                    subtask: text("subtask"),
                    critique: text("critique"),
                    declined: None,
                    reworked: false,
                    resolved: None,
                    accepted: false,
                });
            }
            EventKind::IssueResolved => {
                if let Some(issue) = self.named(d) {
                    issue.resolved = Some(d["critique"].as_str().unwrap_or_default().to_string());
                }
            }
            EventKind::IssueDeclined => {
                if let Some(issue) = self.named(d) {
                    issue.declined = d["reason"].as_str().map(str::to_owned);
                }
            }
            EventKind::IssueReworked => {
                let ids = texts(&d["issues"]);
                self.0.iter_mut().filter(|i| ids.contains(&i.id)).for_each(|i| i.reworked = true);
            }
            // Whoever critiqued it answered for each open one, so those are still there.
            EventKind::SubtaskSucceeded if d["critique"].is_object() && d["skipped"] != true => {
                let scope = d["critique"]["target"].as_str();
                self.0.iter_mut().filter(|i| i.open() && i.in_scope(scope)).for_each(|i| i.reworked = false);
            }
            EventKind::RunMerged | EventKind::RunMergeAsked => {
                for id in accepted_issues(d).into_iter().flatten() {
                    self.0.iter_mut().filter(|i| i.id == id && i.open()).for_each(|i| i.accepted = true);
                }
            }
            _ => {}
        }
    }

    fn named(&mut self, d: &Value) -> Option<&mut Issue> {
        let id = d["id"].as_str()?;
        self.0.iter_mut().find(|i| i.id == id)
    }

    pub fn get(&self, id: &str) -> Option<&Issue> {
        self.0.iter().find(|i| i.id == id)
    }

    pub fn all(&self) -> &[Issue] {
        &self.0
    }

    pub fn open(&self) -> impl Iterator<Item = &Issue> {
        self.0.iter().filter(|i| i.open())
    }

    /// The id the next one gets.
    pub fn next_id(&self) -> String {
        format!("I{}", self.0.len() + 1)
    }
}

/// An issue as somebody hands it in, before it has an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub what: String,
    pub basis: String,
    pub subtask: Option<String>,
}

impl Found {
    /// The issues in tool argument `v`, each named in the errors by `label` and its place. One
    /// without a basis is refused: nobody can act on it or tell whether it is still there.
    pub fn read(v: &Value, label: &str, lang: Lang) -> Result<Vec<Found>, Vec<String>> {
        let Some(items) = v.as_array() else {
            return Err(vec![tr!(
                lang,
                "{label} 必须是数组，没有就交空数组",
                "{label} must be an array; hand in an empty one when there are none"
            )]);
        };
        let (mut found, mut errors) = (vec![], vec![]);
        for (i, item) in items.iter().enumerate() {
            let text = |k: &str| item[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
            let n = i + 1;
            match (text("what"), text("basis")) {
                (Some(what), Some(basis)) => found.push(Found { what, basis, subtask: text("subtask") }),
                (None, _) => errors.push(tr!(lang, "{label} 第 {n} 条没有写 what", "{label} #{n} has no what")),
                (_, None) => errors.push(tr!(
                    lang,
                    "{label} 第 {n} 条没有写 basis：写怎样复现，或者依据是什么",
                    "{label} #{n} has no basis: say how to reproduce it, or what it rests on"
                )),
            }
        }
        if errors.is_empty() { Ok(found) } else { Err(errors) }
    }

    /// What `issue.raised` records about it.
    pub fn data(&self, id: &str, critique: Option<&str>) -> Value {
        let mut d = serde_json::json!({ "id": id, "what": self.what, "basis": self.basis });
        if let Some(s) = &self.subtask {
            d["subtask"] = Value::from(s.as_str());
        }
        if let Some(c) = critique {
            d["critique"] = Value::from(c);
        }
        d
    }
}
