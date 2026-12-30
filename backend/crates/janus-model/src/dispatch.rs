//! What a chat's digital employee hands out to others (`dispatch`) and what comes back of it: the
//! chat's log names each piece of work it dispatched (`work.dispatched`), and each message that
//! tells it what came of one says so in its data (`user.message`, `data.handed`).

use crate::record::LogOwner;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};

/// A piece of work a chat dispatched (`work.dispatched` `data`): the record it became.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkDispatched {
    pub id: String,
    pub owner: LogOwner,
}

/// A piece of work the chat that dispatched it stopped (`work.stopped` `data`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkStopped {
    pub id: String,
    /// Where that record's log was: an end of what it was told up to there is not told again.
    pub until: i64,
}

wire_enum! {
    /// Why a piece of dispatched work comes back to the chat that dispatched it.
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

/// What a piece of dispatched work comes back with, beside the message that tells the chat's agent
/// (`user.message` `data.handed`): what the person reads of it.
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
