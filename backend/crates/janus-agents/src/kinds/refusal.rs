//! What an agent answers a request with when it does not do it (a JSON-RPC error), kept as it came, and
//! what each kind means by it when asked to go back into a session.

use serde_json::Value;

/// An error an agent answered a request with. Reads as what was asked and what it said of it.
#[derive(Clone, Debug)]
pub struct Refusal {
    /// What was asked (`session/load`).
    pub method: String,
    pub code: i32,
    pub message: String,
    /// What came with it; null for nothing.
    pub data: Value,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let said = self.data["details"].as_str().unwrap_or(&self.message);
        write!(f, "{}: {}", self.method, if said.is_empty() { "unknown error" } else { said })
    }
}

impl std::error::Error for Refusal {}

/// Why an agent does not go back into a session (`Profile::refuses`).
// @project-doc docs/interfaces/20261031-acp_integration.md#reopening
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotReopened {
    /// It has no such session: the one answer after which Janus opens a new one.
    Gone,
    /// Another process still has it open.
    InUse,
    /// `session/resume` could not read it, and the agent says to ask `session/load`.
    AskLoad,
    /// Anything else (signed out, out of quota, a fault of its own): the session is as it was.
    Other,
}

/// ACP's "resource not found", which an agent that follows it answers for a session it does not have.
pub const NOT_FOUND: i32 = -32002;
/// JSON-RPC's invalid request, invalid params and internal error.
pub const INVALID_REQUEST: i32 = -32600;
pub const INVALID_PARAMS: i32 = -32602;
pub const INTERNAL: i32 = -32603;

/// As ACP has it, for a kind with nothing of its own to say.
pub fn as_acp(r: &Refusal) -> NotReopened {
    if r.code == NOT_FOUND { NotReopened::Gone } else { NotReopened::Other }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::AgentKind;
    use serde_json::json;

    /// The answers the six kinds really gave (2027-01-01), and ones that must never cost the session.
    #[test]
    fn what_each_kind_means() {
        let of = |kind: AgentKind, method: &str, code, message: &str, data: Value| {
            (kind.profile().refuses)(&Refusal { method: method.into(), code, message: message.into(), data })
        };
        use AgentKind::*;
        use NotReopened::*;
        let (load, resume) = ("session/load", "session/resume");
        for kind in [Claude, Codex] {
            let none = json!({ "sessionId": "s" });
            assert_eq!(of(kind, resume, -32002, "Session not found: s", none), Gone, "{kind:?}");
        }
        let held = json!({ "reason": "thread_active_writer" });
        assert_eq!(of(Codex, resume, -32600, "thread s has an active writer", held), InUse);
        assert_eq!(of(Pi, load, -32602, "Invalid params", json!("Unknown sessionId: s")), Gone);
        let none = json!({ "sessionId": "s" });
        assert_eq!(of(Opencode, resume, -32602, "session not found", none), Gone);
        let none = json!({ "code": "FS_NOT_FOUND" });
        assert_eq!(of(Grok, load, -32603, "Path not found", none), Gone);
        assert_eq!(of(Antigravity, load, -32002, "Session not found", Value::Null), Gone);
        let unread = "Failed to read session s; retry, or load it with session/load";
        assert_eq!(of(Antigravity, resume, -32603, unread, Value::Null), AskLoad);

        for kind in AgentKind::ALL.iter().copied() {
            for (code, message) in [
                (-32000, "Authentication required"),
                (-32003, "Quota exceeded"),
                (-32603, "Internal error"),
                (-32602, "Invalid params"),
                (-32600, "Invalid request"),
            ] {
                assert_eq!(of(kind, load, code, message, Value::Null), Other, "{kind:?}: {message}");
            }
        }
        // In another folder than it ran in, the session is there all the same.
        let elsewhere = json!({ "sessionId": "s", "cwd": "/b", "directory": "/a" });
        assert_eq!(of(Opencode, resume, -32602, "session does not belong to cwd", elsewhere), Other);
    }

    #[test]
    fn a_refusal_reads_as_what_was_asked_and_answered() {
        let mut r = Refusal {
            method: "session/load".into(),
            code: -32603,
            message: "Internal error".into(),
            data: Value::Null,
        };
        assert_eq!(r.to_string(), "session/load: Internal error");
        r.data = json!({ "details": "disk full" });
        assert_eq!(r.to_string(), "session/load: disk full");
        (r.data, r.message) = (Value::Null, String::new());
        assert_eq!(r.to_string(), "session/load: unknown error");
    }
}
