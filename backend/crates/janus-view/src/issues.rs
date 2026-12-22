//! The run's issues (`janus_model::run::issues`) as the person reads them: what is wrong, what
//! it rests on, who found it, where it stands and why the lead leaves it when it does.

use super::words::Words;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_model::run::issues::{Issue, Standing};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct IssueView {
    pub id: String,
    /// In the words of whoever found it.
    pub text: String,
    /// What it rests on, who found it, why the lead leaves it when it does, and that it was changed
    /// with nobody confirming it when that is so (`detail`).
    pub detail: String,
    pub pill: Pill,
}

impl IssueView {
    pub(super) fn of(i: &Issue, w: &Words) -> IssueView {
        let l = w.lang;
        let (text, tone) = match i.standing() {
            Standing::Resolved => (l.pick("已解决", "Resolved"), Tone::Green),
            Standing::Accepted => (l.pick("你接受了", "Accepted by You"), Tone::Gray),
            Standing::Declined => (l.pick("负责人不改", "Left as It Is"), Tone::Amber),
            Standing::Reworked => (l.pick("改过，没确认", "Changed, Unconfirmed"), Tone::Amber),
            Standing::Open => (l.pick("没解决", "Unresolved"), Tone::Amber),
        };
        IssueView {
            id: i.id.clone(),
            text: i.what.clone(),
            detail: detail(i, w),
            pill: Pill { text: text.into(), tone },
        }
    }
}

/// Where an issue comes from and why it stays: 「依据：… · Lei Jun 发现 · 负责人不改：…」.
pub(super) fn detail(i: &Issue, w: &Words) -> String {
    let l = w.lang;
    let (basis, by) = (&i.basis, w.name(&i.by));
    let mut parts = vec![tr!(l, "依据：{basis}", "Basis: {basis}"), tr!(l, "{by} 发现", "Found by {by}")];
    if let Some(reason) = &i.declined {
        parts.push(tr!(l, "负责人不改：{reason}", "The lead leaves it as it is: {reason}"));
    }
    if i.standing() == Standing::Reworked {
        parts.push(Issue::reworked_words(l).into());
    }
    parts.join(" · ")
}
