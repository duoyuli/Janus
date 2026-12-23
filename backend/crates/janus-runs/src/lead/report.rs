//! The lead's report of a round: its final reply, its conclusion split off under the heading its
//! collaboration text asks for; what it suggested for the project's shared context (`remember`'s `shared_context`);
//! and the delivery's text as later sessions are told it.
//! The split is for showing the report in parts: a section not found stays empty and the whole
//! reply is still the delivery (docs/decisions/20261126-lead_report_in_prose.md).

use crate::Runs;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::merge::delivery_text;

impl Runs {
    /// What the lead reports when a turn of it delivers: its last reply, since the earlier ones
    /// narrated the work, without the marker a lead that confirmed its goal to Janus starts with.
    /// The whole turn's text only when no reply was recorded.
    // @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
    /// A confirmation that is the marker alone points back at the report before it: the last reply
    /// with the heading of one since the work last changed, otherwise the reply right before.
    pub fn lead_report(&self, run: &Run, text: &str) -> String {
        let events = janus_base::config::logged(self.k.db.events(&run.hub.id, 0), "reading the lead's last reply");
        let events = events.unwrap_or_default();
        let mut replies = replies_from_last(&events).into_iter();
        let Some(last) = replies.next() else { return text.to_string() };
        match janus_model::session::goal_settle::confirmed(&last) {
            Some("") => {}
            Some(report) => return report.to_string(),
            None => return last,
        }
        // Newer than anything the report is about: the lead may have said more since it wrote it.
        let since = events.iter().rposition(|e| {
            matches!(e.kind(), EventKind::RunDelivered | EventKind::SubtaskSucceeded | EventKind::CritiqueOpened)
        });
        let recent = replies_from_last(&events[since.map_or(0, |i| i + 1)..]);
        let report = recent.into_iter().skip(1).find(|r| !LeadReport::of(r).headline.is_empty());
        report.or_else(|| replies.next()).unwrap_or(last)
    }
}

/// A heading Janus asks the lead for in its run's language and reads back in either.
pub struct Heading {
    pub zh: &'static str,
    pub en: &'static str,
}

/// The heading of the lead's conclusion in its final reply, a sentence or two (see `goal_collaboration`).
pub const HEADLINE_HEADING: Heading = Heading { zh: "结论", en: "Conclusion" };

/// The lead's last message taken apart: the conclusion the lead's collaboration text (`goal_collaboration`) asks it to
/// open with, under its heading, and the rest.
#[derive(Debug, Default, PartialEq)]
pub struct LeadReport {
    /// The message without the conclusion.
    pub summary: String,
    /// The conclusion in a sentence or two (`HEADLINE_HEADING`); empty when the lead left none.
    pub headline: String,
}

/// The first section of `text` under a heading spelled one of `names` (any level, bold or not, a
/// trailing colon or not), up to the next heading: its lines without list markers, and `text`
/// without it. No such heading leaves `text` as it is.
pub fn take_section(text: &str, names: &[&str]) -> (String, Vec<String>) {
    let lines: Vec<&str> = text.lines().collect();
    let is_heading = |l: &str| {
        let t = l.trim().trim_start_matches('#').replace("**", "");
        let heading = t.trim().trim_end_matches(['：', ':']).trim();
        names.iter().any(|n| heading.eq_ignore_ascii_case(n))
    };
    let Some(start) = lines.iter().position(|l| is_heading(l)) else {
        return (text.to_string(), vec![]);
    };
    let end =
        lines[start + 1..].iter().position(|l| l.trim_start().starts_with('#')).map_or(lines.len(), |i| start + 1 + i);
    let items = lines[start + 1..end]
        .iter()
        .map(|l| {
            let t = l.trim();
            let t = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).unwrap_or(t);
            let t = t
                .split_once(". ")
                .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                .map_or(t, |(_, rest)| rest);
            t.trim().to_string()
        })
        .filter(|l| !l.is_empty())
        .collect();
    let rest = [&lines[..start], &lines[end..]].concat().join("\n");
    (rest.trim().to_string(), items)
}

/// The lead's replies, newest first: each run of its messages that nothing else of its session
/// (a tool call, a prompt from Janus, a message) interrupts.
pub fn replies_from_last(events: &[Event]) -> Vec<String> {
    let lead = |e: &&Event| {
        e.in_lead_session()
            && !matches!(
                e.kind(),
                EventKind::MemberStatus | EventKind::SessionUsage | EventKind::MemberThought | EventKind::MessageRouted
            )
    };
    let mut replies = vec![];
    let mut part: Vec<&str> = vec![];
    for e in events.iter().filter(lead).rev() {
        match e.kind() {
            EventKind::MemberMessage => part.extend(e.data.as_ref().and_then(|d| d["text"].as_str())),
            _ if !part.is_empty() => {
                replies.push(part.drain(..).rev().collect::<String>().trim().to_string());
            }
            _ => {}
        }
    }
    if !part.is_empty() {
        replies.push(part.into_iter().rev().collect::<String>().trim().to_string());
    }
    replies
}

/// The lines the lead suggested this round for the project's shared context (`remember` with a
/// `shared_context`, events after `since`), each once, in the order it suggested them.
// @project-doc docs/domains/20261031-agents_and_employees.md#shared_context
pub fn shared_context_suggestions(events: &[Event], since: i64) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for e in
        events.iter().filter(|e| e.seq > since && e.kind() == EventKind::MemoryRemembered && e.actor() == Actor::Lead)
    {
        if let Some(line) = e.data.as_ref().and_then(|d| d["sharedContext"].as_str()).filter(|l| !l.is_empty())
            && !lines.iter().any(|l| l == line)
        {
            lines.push(line.to_string());
        }
    }
    lines
}

/// The last delivery in the event log as one text (`delivery_text`).
pub fn delivery_summary(events: &[Event]) -> String {
    events
        .iter()
        .rev()
        .find(|e| e.kind() == EventKind::RunDelivered)
        .and_then(|e| e.data.as_ref())
        .map(delivery_text)
        .unwrap_or_default()
}

impl Heading {
    pub fn in_(&self, lang: Lang) -> &'static str {
        lang.pick(self.zh, self.en)
    }
}

impl LeadReport {
    pub fn of(text: &str) -> LeadReport {
        let names = |h: &Heading| [h.zh, h.en];
        let (rest, headline) = take_section(text, &names(&HEADLINE_HEADING));
        LeadReport { summary: rest.trim().to_string(), headline: headline.join("\n") }
    }
}
