//! Operating this computer in a session (`janus_agents::computer_use`): the session of an agent that can
//! gets OpenAI's program as a server of its own when it opens, and what its calls showed of the
//! program goes to the agent's line on the settings page.

use crate::calls::Caller;
use crate::ctx::Ctx;
use crate::{Holder, Member, Sessions};
use anyhow::{Context, Result, bail};
use janus_agents::computer_use::{Given, SERVER, Seen};
use janus_library::{Body, Delivery, McpServer, Resource};
use janus_model::session::SessionKey;
use janus_model::tools::CallEnd;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;

/// The start of what the program answers while macOS has not let it look at the screen or operate
/// apps: "… are not granted", "… are still pending". It does not say which of the two is missing, so
/// the settings page names both.
const NOT_PERMITTED: &str = "Computer Use permissions are";

impl Sessions {
    /// The server a session of `m` operates this computer with; none for an agent that cannot or has no
    /// copy yet, and for a holder nobody follows.
    pub(crate) fn computer_use<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey, m: &Member) -> Option<Value> {
        if !h.operates_computer() {
            return None;
        }
        Some(match self.agents.computer_use_given(&m.agent, m.kind)? {
            Given::Program(server) => server,
            Given::Served => self.session_server(h, seat, SERVER, "/computer-use"),
        })
    }

    /// A message to the server the open session in `seat` of `h` operates this computer through, which starts with
    /// its first and ends with the session (`AcpConn`). For a request, what comes of it.
    pub fn computer_use_request<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<UnboundedReceiver<Value>>> {
        let (conn, member) = {
            let st = h.hub().st.lock().unwrap();
            let open = st.sessions.get(seat).context("the session is not open")?;
            (open.conn.clone(), open.member.clone())
        };
        let m = h.hub().member(&member).context("no such member")?;
        if !h.operates_computer() || !matches!(self.agents.computer_use_given(&m.agent, m.kind), Some(Given::Served)) {
            bail!("this session does not operate the computer");
        }
        conn.computer_use(|| self.agents.serve_computer_use(&m.agent, m.kind), message)
    }

    /// The library items of `m` its session reaches through Janus's routers, and those it does
    /// not, with why: the same program from the library, when the session has its own. Through the
    /// router it would not work anyway: it only answers to OpenAI's `codex`.
    pub(crate) fn routed_items<H: Holder + ?Sized>(&self, h: &H, m: &Member) -> (Vec<Resource>, Vec<Delivery>) {
        let (rest, own) = self.items_given(m, h.operates_computer());
        let why = h
            .hub()
            .lang
            .pick("这个 Agent 已经自带同一个程序，不重复给", "this agent already comes with the same program");
        (rest, own.iter().map(|i| Delivery::skipped(i, why)).collect())
    }

    /// The library items of `m` a session of theirs is given, and those it is not since it has the
    /// same program as its own; `operates_computer` says whether it may (`Holder::operates_computer`).
    pub fn items_given(&self, m: &Member, operates_computer: bool) -> (Vec<Resource>, Vec<Resource>) {
        let own = operates_computer
            && m.resources.iter().any(same_program)
            && self.agents.computer_use_given(&m.agent, m.kind).is_some();
        m.resources.iter().cloned().partition(|i| !(own && same_program(i)))
    }

    /// What a finished call says of the program, when it is one of the program's or the report
    /// that it did not start.
    pub(crate) fn heed_computer_use<H: Holder + ?Sized>(&self, h: &H, call: &Value, end: CallEnd, ctx: &Ctx<'_>) {
        let Some(m) = h.hub().member(ctx.member).filter(|m| m.kind.profile().computer_use.is_some()) else { return };
        let Some(seen) = seen(call, &Caller::new(m.kind, &h.hub().id), end) else { return };
        self.agents.computer_use_seen(&m.agent, seen);
    }
}

/// Whether library item `i` starts OpenAI's program, wherever that copy is.
fn same_program(i: &Resource) -> bool {
    match &i.body {
        Body::Mcp { server: McpServer::Stdio { command, .. } } => command.ends_with("/SkyComputerUseClient"),
        _ => false,
    }
}

/// Codex's runtime reports a server that did not start as a failed call of its own, titled
/// `mcp__<server>__startup`.
fn seen(call: &Value, by: &Caller, end: CallEnd) -> Option<Seen> {
    let said = || crate::calls::output_text(call);
    if end == CallEnd::Failed && call["title"].as_str() == Some(&format!("mcp__{SERVER}__startup")) {
        return Some(Seen::NotStarted(said()));
    }
    if !crate::calls::on_server(call, by, SERVER) {
        return None;
    }
    if said().contains(NOT_PERMITTED) {
        return Some(Seen::NotPermitted);
    }
    (end == CallEnd::Completed).then_some(Seen::Works)
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::kinds::AgentKind;
    use serde_json::json;

    #[test]
    fn a_call_says_how_the_program_stands() {
        let call = |server: &str, text: &str| {
            json!({ "title": "x", "rawInput": { "server": server, "tool": "list_apps", "arguments": {} },
                    "_meta": { "is_mcp_tool_call": true },
                    "content": [{ "type": "content", "content": { "type": "text", "text": text } }] })
        };
        let seen = |call: &Value, end| super::seen(call, &Caller::new(AgentKind::Codex, "r1"), end);
        assert_eq!(seen(&call(SERVER, "Calculator"), CallEnd::Completed), Some(Seen::Works));
        for said in ["Computer Use permissions are not granted", "Computer Use permissions are still pending. Wait."] {
            assert_eq!(seen(&call(SERVER, said), CallEnd::Completed), Some(Seen::NotPermitted));
            assert_eq!(seen(&call(SERVER, said), CallEnd::Failed), Some(Seen::NotPermitted));
        }
        assert_eq!(seen(&call(SERVER, "no such app"), CallEnd::Failed), None, "says nothing of the program");
        assert_eq!(seen(&call("github", "Computer Use permissions are not granted"), CallEnd::Completed), None);
        let startup = |server: &str| {
            json!({ "title": format!("mcp__{server}__startup"),
                    "content": [{ "type": "content", "content": { "type": "text", "text": "it exited" } }] })
        };
        assert_eq!(seen(&startup(SERVER), CallEnd::Failed), Some(Seen::NotStarted("it exited".into())));
        assert_eq!(seen(&startup("github"), CallEnd::Failed), None);
    }
}
