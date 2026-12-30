//! What is wrong with a run's work and who said so, and what whoever did it says is missing from it
//! (`IssueKind`): one list for the whole run, read from its events. An issue is resolved by a later critique that finds it gone, never deleted: the lead can
//! only say why it leaves one as it is, and the person sees both. Fixed by whoever did the work is not
//! resolved: that it was changed is on record, and that nobody confirmed it (`Issue::reworked`).

use crate::json::texts;
use crate::quote::quoted_under;
use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::run::critique::Scope;
use crate::run::merge::accepted_issues;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

wire_enum! {
    /// What an entry of the list is (`issue.raised` `data.kind`).
    pub enum IssueKind {
        /// The work is wrong, broken or falls short: somebody fixes it, and it holds the merge.
        Fault = "fault",
        /// Whoever did the work says what it did not do, could not find or estimated. The person is
        /// told; it is fixed only when a critique says it can be and has to be (`Issue::required`).
        Gap = "gap",
    }
}

/// A critique's word that a gap is to be closed (`issue.required`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Required {
    pub critique: String,
    /// When it counts as closed.
    pub how: String,
}

/// Something found wrong, or missing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub id: String,
    pub kind: IssueKind,
    /// What is wrong or missing, in the words of whoever found it.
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
    /// The critique that wants this gap closed, and how.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<Required>,
    /// The subtask whose assignee is to fix it, when the critique names another than `subtask`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_by: Option<String>,
    /// The subtasks whose work has to follow the fix.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affects: Vec<String>,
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
    /// A gap nobody asked to have closed: something to know, not something wrong.
    Known,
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
            _ if self.known_gap() => Standing::Known,
            _ if self.declined.is_some() => Standing::Declined,
            _ if self.reworked => Standing::Reworked,
            _ => Standing::Open,
        }
    }

    /// Still so, as far as anyone knows, and not accepted as it is.
    pub fn open(&self) -> bool {
        self.resolved.is_none() && !self.accepted
    }

    /// A gap no critique asked to have closed.
    pub fn known_gap(&self) -> bool {
        self.kind == IssueKind::Gap && self.required.is_none()
    }

    /// Open, and something is wrong: it holds the merge, fixed without anyone confirming it or left
    /// as it is by the lead among them.
    pub fn wrong(&self) -> bool {
        self.open() && !self.known_gap()
    }

    /// Wrong, and the lead did not say it stays: somebody is to deal with it.
    pub fn to_fix(&self) -> bool {
        self.wrong() && self.declined.is_none()
    }

    /// The subtask whose assignee is to fix it, when that is known.
    pub fn fixer(&self) -> Option<&str> {
        self.fix_by.as_deref().or(self.subtask.as_deref())
    }

    /// It is about the work of `scope`: the whole run's, or one subtask's.
    pub fn in_scope(&self, scope: Scope<'_>) -> bool {
        scope.is_none() || self.subtask.as_deref() == scope
    }

    /// What is said of one whose standing is `Reworked`.
    pub fn reworked_words(lang: Lang) -> &'static str {
        lang.pick("已经改过，还没有人再确认", "Changed since, and not confirmed by anyone yet")
    }

    /// The issue as an agent reads it: its id, what is wrong, the basis and, for a gap to close,
    /// when it is closed.
    pub fn line(&self, lang: Lang) -> String {
        let Issue { id, what, basis, .. } = self;
        let line = tr!(lang, "- {id}：{what}\n  依据：{basis}", "- {id}: {what}\n  Basis: {basis}");
        match &self.required {
            Some(Required { how, .. }) => {
                tr!(lang, "{line}\n  怎样算改好：{how}", "{line}\n  Fixed when: {how}")
            }
            None => line,
        }
    }

    /// `line` for another agent than the one that found it: what that one wrote is `quoted_under` its id.
    pub fn told(&self, lang: Lang) -> String {
        let Issue { id, what, basis, .. } = self;
        let mut words = tr!(lang, "{what}\n依据：{basis}", "{what}\nBasis: {basis}");
        if let Some(Required { how, .. }) = &self.required {
            words.push_str(&tr!(lang, "\n怎样算改好：{how}", "\nFixed when: {how}"));
        }
        format!("- {id}{}", quoted_under(&words, lang))
    }

    /// The same for the lead, with that it was changed when it was.
    pub fn line_for_lead(&self, lang: Lang) -> String {
        let line = self.told(lang);
        match self.standing() {
            Standing::Reworked => format!("{line}\n  {}", Issue::reworked_words(lang)),
            Standing::Resolved | Standing::Accepted | Standing::Known | Standing::Declined | Standing::Open => line,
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
                let Some(kind) = d["kind"].as_str().and_then(IssueKind::parse) else { return };
                self.0.push(Issue {
                    id,
                    kind,
                    what,
                    basis: text("basis").unwrap_or_default(),
                    by: e.actor.clone(),
                    subtask: text("subtask"),
                    critique: text("critique"),
                    required: None,
                    fix_by: text("fixBy"),
                    affects: texts(&d["affects"]),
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
            EventKind::IssueRequired => {
                if let Some(issue) = self.named(d) {
                    let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
                    issue.required = Some(Required { critique: text("critique"), how: text("how") });
                    issue.fix_by = d["fixBy"].as_str().map(str::to_owned);
                    issue.affects = texts(&d["affects"]);
                    // Whoever looked at it says otherwise than the lead did of the gap.
                    issue.declined = None;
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

    /// The open one that says the same of the same subtask's work, word for word.
    pub fn same(&self, f: &Found) -> Option<&Issue> {
        self.open().find(|i| i.what.trim() == f.what.trim() && i.subtask == f.subtask)
    }

    /// The id the next one gets.
    pub fn next_id(&self) -> String {
        format!("I{}", self.0.len() + 1)
    }
}

/// Who a critique wants something fixed by, and whose work follows the fix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fixing {
    pub by: Option<String>,
    pub affects: Vec<String>,
}

impl Fixing {
    /// From an item of a critique's `found` or `gaps`.
    pub fn read(item: &Value) -> Fixing {
        let by = item["fix_by"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        Fixing { by, affects: texts(&item["affects"]) }
    }

    fn put(&self, d: &mut Value) {
        if let Some(by) = &self.by {
            d["fixBy"] = Value::from(by.as_str());
        }
        if !self.affects.is_empty() {
            d["affects"] = Value::from(self.affects.clone());
        }
    }
}

/// An issue as somebody hands it in, before it has an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub what: String,
    pub basis: String,
    pub subtask: Option<String>,
    pub fixing: Fixing,
}

/// A gap on the list a critique wants closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToClose {
    pub issue: String,
    pub how: String,
    pub fixing: Fixing,
}

impl ToClose {
    /// The gaps in tool argument `v` (`report_issues` `gaps`); each names one of `gaps` and says
    /// when it is closed.
    pub fn read(v: &Value, gaps: &[&str], lang: Lang) -> Result<Vec<ToClose>, Vec<String>> {
        let Some(items) = v.as_array() else {
            if gaps.is_empty() {
                return Ok(vec![]);
            }
            return Err(vec![tr!(
                lang,
                "没有交 gaps：逐条看过已知缺口，只写要补的；都不用补就交空数组",
                "gaps is missing: look at each known gap and list only those to be closed; hand in an empty array when none is"
            )]);
        };
        let (mut close, mut errors) = (vec![], vec![]);
        for (i, item) in items.iter().enumerate() {
            let n = i + 1;
            let text = |k: &str| item[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
            match (text("issue"), text("how")) {
                (Some(id), _) if !gaps.contains(&id.as_str()) => errors.push(tr!(
                    lang,
                    "gaps 第 {n} 条：{id} 不在要判断的已知缺口里",
                    "gaps #{n}: {id} is not one of the known gaps to judge"
                )),
                (Some(issue), Some(how)) => close.push(ToClose { issue, how, fixing: Fixing::read(item) }),
                (None, _) => errors.push(tr!(lang, "gaps 第 {n} 条没有写 issue", "gaps #{n} has no issue")),
                (_, None) => errors.push(tr!(
                    lang,
                    "gaps 第 {n} 条没有写 how：写怎样算改好",
                    "gaps #{n} has no how: say when it counts as closed"
                )),
            }
        }
        if errors.is_empty() { Ok(close) } else { Err(errors) }
    }

    /// What `issue.required` records about it.
    pub fn data(&self, critique: &str) -> Value {
        let mut d = serde_json::json!({ "id": self.issue, "critique": critique, "how": self.how });
        self.fixing.put(&mut d);
        d
    }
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
                (Some(what), Some(basis)) => {
                    found.push(Found { what, basis, subtask: text("subtask"), fixing: Fixing::default() })
                }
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
    pub fn data(&self, id: &str, kind: IssueKind, critique: Option<&str>) -> Value {
        let mut d = serde_json::json!({ "id": id, "kind": kind, "what": self.what, "basis": self.basis });
        if let Some(s) = &self.subtask {
            d["subtask"] = Value::from(s.as_str());
        }
        if let Some(c) = critique {
            d["critique"] = Value::from(c);
        }
        self.fixing.put(&mut d);
        d
    }
}
