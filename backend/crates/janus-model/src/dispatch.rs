//! What the liaison hands out to others (`dispatch`), in a chat or as a Loop, and what comes back of it:
//! the session's log names each piece of work it dispatched (`work.dispatched`). A chat is told what came of
//! one by a message that says so in its data (`user.message`, `data.handed`); a Loop's log notes it
//! (`loop.dispatch_ended`), and its next wake tells it.

use crate::record::LogOwner;
use janus_base::text::short_sha;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};

/// A piece of work a chat or a Loop dispatched (`work.dispatched` `data`): the record it became.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkDispatched {
    pub id: String,
    pub owner: LogOwner,
}

/// A piece of work whoever dispatched it stopped (`work.stopped` `data`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkStopped {
    pub id: String,
    /// Where that record's log was: an end of what it was told up to there is not told again.
    pub until: i64,
    /// Why, when whoever stopped it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What dispatched work changed, found on the branch it was to go to (`work.merged` `data`), in the chat
/// or Loop that dispatched it. Janus reads it off Git; no tool brings it there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkMerged {
    pub id: String,
    #[serde(flatten)]
    pub there: Merged,
}

/// What was brought to a branch, as `work.merged` and `run.merged` have it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Merged {
    pub branch: String,
    /// The commit on the branch that holds the result.
    pub result: String,
    /// The commit the branch was on before, when what came is `onto..result`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onto: Option<String>,
    /// How many files it changed; none when nobody counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<usize>,
    /// How many commits it came in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commits: Option<usize>,
    /// Between `onto` and `result` are commits of others too, so taking back all of them takes back more
    /// than this work.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mixed: bool,
    /// `result` is a merge commit, which `git revert` takes back only with `-m 1`.
    pub merge_commit: bool,
    /// Who brought it there; none when Janus cannot tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<MergedBy>,
    /// Why it could go there, in the words of whoever did.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
}

wire_enum! {
    /// Who brought a result to the branch.
    pub enum MergedBy {
        /// Janus, at a delivery with nothing left open.
        Janus = "janus",
        /// The goal run's lead, when the person said so.
        Lead = "lead",
        /// The chat that dispatched the work.
        Chat = "chat",
        /// The Loop that dispatched it, on its own judgement.
        Loop = "loop",
        /// The person, themselves.
        Person = "person",
    }
}

impl Merged {
    /// The command that takes it back, and nothing else; none when no one command does.
    pub fn undo(&self) -> Option<String> {
        let at = short_sha(&self.result);
        match &self.onto {
            _ if self.mixed || at.is_empty() => None,
            _ if self.merge_commit => Some(format!("git revert -m 1 {at}")),
            Some(onto) if self.commits != Some(1) => Some(format!("git revert {}..{at}", short_sha(onto))),
            _ => Some(format!("git revert {at}")),
        }
    }
}

wire_enum! {
    /// Why a piece of dispatched work comes back to whoever dispatched it.
    pub enum HandedWhy {
        /// Whoever works on it is done with what it was last told, or has something to say first.
        Done = "done",
        /// The person stopped it.
        Stopped = "stopped",
        /// It broke off or failed.
        Failed = "failed",
        /// Its Agent is out of quota, and the person says how it goes on.
        OutOfQuota = "out_of_quota",
        /// It asks something before it goes on.
        Asked = "asked",
    }
}

/// What a piece of dispatched work comes back with (`user.message` `data.handed`, `loop.dispatch_ended`
/// `data`): what the person reads of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandedBack {
    /// The record that did it.
    pub id: String,
    /// What it was called then, and who did it: the one person, or the team.
    pub title: String,
    pub who: String,
    pub why: HandedWhy,
    /// Where its own log was: what it was told or did up to there is what this is about, so the
    /// same end is told once.
    pub until: i64,
    /// Its own words, in Markdown: the reply, the question, or why it broke off.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// The question or approval it asks, by its key (`HandedWhy::Asked`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// What became of a message that tells a chat what came of work it dispatched
/// (`janus_ports::SoloStarts::hand_back`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandedTo {
    /// Its agent reads it: now, or once its turn is over.
    Told,
    /// It is in the chat and read once the chat goes on: its Agent is out of quota, or its session
    /// could not be opened now.
    Left,
    /// The person stopped the chat for good; nothing was written there.
    Stopped,
    /// There is no such chat any more: deleted, or a team's goal run by now.
    Gone,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `-m 1` is for a merge commit alone (`git revert` refuses it for any other), and what others
    /// committed in between is not taken back along with it.
    #[test]
    fn what_came_is_taken_back_as_it_came() {
        let undo = |m: Merged| m.undo().unwrap_or_default();
        let one = Merged { result: "a1b2c3d4e5".into(), ..Merged::default() };
        assert_eq!(undo(one.clone()), "git revert a1b2c3d4");
        assert_eq!(undo(Merged { merge_commit: true, ..one.clone() }), "git revert -m 1 a1b2c3d4");
        let several = Merged { onto: Some("0011223344".into()), commits: Some(3), ..one };
        assert_eq!(undo(several.clone()), "git revert 00112233..a1b2c3d4");
        assert_eq!(undo(Merged { commits: Some(1), ..several.clone() }), "git revert a1b2c3d4");
        assert_eq!(Merged { mixed: true, ..several }.undo(), None);
        assert_eq!(Merged::default().undo(), None);
    }
}
