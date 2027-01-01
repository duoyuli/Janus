//! A chat's running turn, open in the summary as well: what the agent says, runs and changes shows in the
//! order it came, and the turn folds to its line once its reply is there. One that was cut short stays open,
//! so that where it stopped can be seen. A team's and a Loop's conversations stay one line a turn: several
//! are followed at once there.

use super::{data, headings, text, truthy};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use std::collections::HashMap;

/// Where each call of a conversation began, by its agent and id: its record comes once it is over, after
/// what else happened meanwhile. An id may be used again in a later turn.
#[derive(Default)]
pub(super) struct Begun(HashMap<String, Vec<i64>>);

impl Begun {
    pub(super) fn of(evs: &[&Event]) -> Begun {
        let started = evs.iter().filter(|e| e.kind() == EventKind::ToolStarted);
        let mut begun = Begun::default();
        for (k, seq) in started.filter_map(|e| Some((key(e)?, e.seq))) {
            begun.0.entry(k).or_default().push(seq);
        }
        begun
    }

    /// The seq `e` keeps from its start to its end: a call's first, any other event's own.
    pub(super) fn seq(&self, e: &Event) -> i64 {
        let ended = matches!(e.kind(), EventKind::ToolCall | EventKind::ToolCompleted);
        let starts = ended.then(|| key(e)).flatten().and_then(|k| self.0.get(&k));
        starts.and_then(|all| all.iter().rfind(|&&at| at < e.seq).copied()).unwrap_or(e.seq)
    }

    /// `evs` with each call where it began, so that a row does not move when its call comes back.
    pub(super) fn in_order<'a>(&self, evs: &[&'a Event]) -> Vec<&'a Event> {
        let mut out = evs.to_vec();
        out.sort_by_key(|e| self.seq(e));
        out
    }
}

fn key(e: &Event) -> Option<String> {
    let id = &data(e)["callId"];
    truthy(id).then(|| format!("{}:{}", e.actor, text(id)))
}

/// A call with a line of its own: what it ran or changed is what the person follows. Reading and searching
/// in a row are one line.
pub(super) fn stands_alone(e: &Event) -> bool {
    let d = data(e);
    !d["mcp"].is_object() && matches!(text(&d["tool"]).as_str(), "execute" | "edit" | "delete" | "move")
}

/// Whether a turn that is over ended short of an answer: without a word, or stopped after its last ones.
pub(super) fn cut_short(items: &[&Event], replied: bool) -> bool {
    let said = items.iter().rposition(|e| e.kind() == EventKind::MemberMessage).map_or(0, |k| k + 1);
    !replied || items[said..].iter().any(|e| super::turns::ended_it(e))
}

/// What the agent last said it was thinking about.
pub(super) fn heading(items: &[&Event]) -> Option<String> {
    let thoughts = items.iter().rev().filter(|e| e.kind() == EventKind::MemberThought);
    thoughts.into_iter().find_map(|e| headings::newest(&text(&data(e)["text"])))
}
