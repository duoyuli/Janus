//! Operating this Mac in a session (`janus_agents::computer_use`): the session of an agent that can
//! gets OpenAI's program as a server of its own when it opens, and what its calls showed of the
//! program goes to the agent's line on the settings page.

use crate::ctx::Ctx;
use crate::{Holder, Member, Sessions};
use janus_agents::computer_use::{SERVER, Seen};
use janus_library::{Body, Delivery, McpServer, Resource};
use janus_model::tools::CallEnd;
use serde_json::Value;

/// The start of what the program answers while macOS has not let it look at the screen or operate
/// apps: "… are not granted", "… are still pending". It does not say which of the two is missing, so
/// the settings page names both.
const NOT_PERMITTED: &str = "Computer Use permissions are";

impl Sessions {
    /// The server a session of `m` operates this Mac with; none for an agent that cannot or has no
    /// copy yet, and for a holder nobody follows.
    // @project-doc docs/interfaces/20261031-acp_integration.md#computer_use
    pub(crate) fn computer_use<H: Holder + ?Sized>(&self, h: &H, m: &Member) -> Option<Value> {
        if h.operates_mac() { self.agents.computer_use_server(&m.agent, m.kind) } else { None }
    }

    /// The library items of `m` its session reaches through Janus's routers, and those it does
    /// not, with why: the same program from the library, when the session has its own. Through the
    /// router it would not work anyway: it only answers to OpenAI's `codex`.
    pub(crate) fn routed_items<H: Holder + ?Sized>(&self, h: &H, m: &Member) -> (Vec<Resource>, Vec<Delivery>) {
        let (rest, own) = self.items_given(m, h.operates_mac());
        let why = h
            .hub()
            .lang
            .pick("这个 Agent 已经自带同一个程序，不重复给", "this agent already comes with the same program");
        (rest, own.iter().map(|i| Delivery::skipped(i, why)).collect())
    }

    /// The library items of `m` a session of theirs is given, and those it is not since it has the
    /// same program as its own; `operates_mac` says whether it may (`Holder::operates_mac`).
    pub fn items_given(&self, m: &Member, operates_mac: bool) -> (Vec<Resource>, Vec<Resource>) {
        let own = operates_mac
            && m.resources.iter().any(same_program)
            && self.agents.computer_use_server(&m.agent, m.kind).is_some();
        m.resources.iter().cloned().partition(|i| !(own && same_program(i)))
    }

    /// What a finished call says of the program, when it is one of the program's or the report
    /// that it did not start.
    pub(crate) fn heed_computer_use<H: Holder + ?Sized>(&self, h: &H, call: &Value, end: CallEnd, ctx: &Ctx<'_>) {
        let Some(seen) = seen(call, end) else { return };
        let Some(m) = h.hub().member(ctx.member).filter(|m| m.kind.profile().computer_use.is_some()) else { return };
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
fn seen(call: &Value, end: CallEnd) -> Option<Seen> {
    let said = || crate::calls::output_text(call);
    if end == CallEnd::Failed && call["title"].as_str() == Some(&format!("mcp__{SERVER}__startup")) {
        return Some(Seen::NotStarted(said()));
    }
    if !crate::calls::on_server(call, SERVER) {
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
    use serde_json::json;

    #[test]
    fn a_call_says_how_the_program_stands() {
        let call = |server: &str, text: &str| {
            json!({ "title": "x", "rawInput": { "server": server, "tool": "list_apps", "arguments": {} },
                    "content": [{ "type": "content", "content": { "type": "text", "text": text } }] })
        };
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
