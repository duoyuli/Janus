//! What an open session shows of itself that is not on record: how full its context is and the call it
//! is in. Both change many times in a turn and only the newest counts, so the session layer keeps them
//! in memory (`janus_session::now`) and a record's page reads them from there.

use super::SessionKey;
use super::status::MemberStatus;

/// How full a session's context is, as its agent last said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextRead {
    pub used: Option<i64>,
    pub size: Option<i64>,
    /// When it said so (ms).
    pub at: i64,
}

impl ContextRead {
    /// Take in a newer reading. A `used` of 0 says nothing yet: what it said before stands.
    pub fn read(&mut self, used: Option<i64>, size: Option<i64>, at: i64) {
        self.used = used.filter(|u| *u > 0).or(self.used);
        self.size = size.filter(|s| *s > 0).or(self.size);
        self.at = at;
    }
}

/// The call an agent is in, as it words it now: an agent often names a call only once it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InCall {
    pub id: String,
    pub phase: MemberStatus,
    pub title: String,
}

/// One open session as it is now.
#[derive(Clone, Debug)]
pub struct Now {
    pub session: SessionKey,
    pub member: String,
    /// When it last showed a sign of work (ms), as the watchdog has it; 0 for a chat, which it does not follow.
    pub heard: i64,
    pub context: Option<ContextRead>,
    pub call: Option<InCall>,
    /// Its agent takes a message into the running turn; otherwise one waits for the turn to end.
    pub steers: bool,
}
