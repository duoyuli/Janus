//! An agent making room in its context (`session.compaction`): what the session layer writes as the
//! agent says how it goes, and what the view and the event's words read back.

use janus_base::lang::Lang;
use janus_base::text::{compact, one_line};
use janus_base::{tr, wire_enum};
use serde::{Deserialize, Serialize};

wire_enum! {
    /// How far a compaction is, by the names ACP gives it.
    pub enum CompactionState {
        InProgress = "in_progress",
        Completed = "completed",
        Failed = "failed",
        /// Called off, or its turn was over before it was.
        Cancelled = "cancelled",
    }
}

/// One compaction as it stands: the data of a `session.compaction`, each of which says all that is known
/// by then, so the newest of a compaction stands for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compaction {
    pub state: CompactionState,
    /// The seq of the event that first told of it; none on that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<i64>,
    /// The tokens in the context before it and after, when the agent says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
    /// Why it failed, in the agent's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Compaction {
    pub fn new(state: CompactionState) -> Compaction {
        Compaction { state, of: None, before: None, after: None, error: None }
    }

    /// What it says to the person in `l`; in Chinese it is also the event's text.
    pub fn text(&self, l: Lang) -> String {
        match self.state {
            CompactionState::InProgress => l.pick("正在压缩上下文", "Compacting the context").into(),
            CompactionState::Failed => l.pick("上下文没有压缩成功", "Couldn't compact the context").into(),
            CompactionState::Cancelled => l.pick("上下文没有压缩完", "Compacting the context was cut short").into(),
            CompactionState::Completed => {
                let done = l.pick("已压缩上下文", "Context compacted");
                match (self.before.map(compact), self.after.map(compact)) {
                    (Some(before), Some(after)) => format!("{done} · {before} → {after} tokens"),
                    (Some(before), None) => {
                        tr!(l, "{done} · 压缩前 {before} tokens", "{done} · {before} tokens before")
                    }
                    (None, Some(after)) => tr!(l, "{done} · 压缩后 {after} tokens", "{done} · {after} tokens after"),
                    (None, None) => done.into(),
                }
            }
        }
    }

    /// Why it failed, for the person: the agent's words on one line. Claude Code gives a code for one it
    /// began by itself (`too_few_groups`, `exhausted`), which says nothing to them but the one put in words.
    pub fn why(&self, l: Lang) -> Option<String> {
        match self.error.as_deref().map(str::trim)? {
            "too_few_groups" => {
                Some(l.pick("前面的对话太少，没有可以压缩的", "Too little was said before to compact").into())
            }
            why if why.contains(char::is_whitespace) => Some(one_line(why, 200)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_big_the_context_was_only_when_the_agent_did() {
        let of = |before, after| Compaction { before, after, ..Compaction::new(CompactionState::Completed) };
        assert_eq!(of(Some(13_219), Some(3_405)).text(Lang::Zh), "已压缩上下文 · 13.2K → 3.4K tokens");
        assert_eq!(of(Some(13_219), None).text(Lang::En), "Context compacted · 13.2K tokens before");
        assert_eq!(of(None, None).text(Lang::Zh), "已压缩上下文");
    }

    #[test]
    fn a_code_is_no_reason() {
        let why = |error: &str| {
            Compaction { error: Some(error.into()), ..Compaction::new(CompactionState::Failed) }.why(Lang::Zh)
        };
        assert_eq!(why("too_few_groups").unwrap(), "前面的对话太少，没有可以压缩的");
        assert_eq!(why("exhausted"), None);
        assert_eq!(why("Model request failed:\noverloaded").unwrap(), "Model request failed: overloaded");
    }
}
