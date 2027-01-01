//! The agents an agent hands work to by itself (its subagents), as each kind tells the client of them
//! over ACP. None says it the same way, so what a message comes to is worked out here (`Subagents::read`)
//! and the session layer knows only `News`.

use serde_json::{Value, json};

/// How a kind tells of its subagents. None (`Profile::subagents`) for a kind without any.
pub struct Subagents {
    /// What message `method` of the session `root` says of one; `None` when it is the session's own.
    pub read: fn(root: &str, method: &str, params: &Value) -> Option<News>,
    /// The subagent a request to the client comes from; `None` when the session itself asks.
    pub asking: fn(root: &str, params: &Value) -> Option<String>,
    /// Whether a tool call of the session only hands work to one or waits for it: what the subagent's own
    /// line says.
    pub stands_for: fn(call: &Value) -> bool,
    /// The request that has a fresh process of the agent replay all a subagent did. None for a kind that
    /// keeps it to itself: its line cannot be opened.
    pub replay: Option<ReplayWith>,
    /// How what its replay says it was told begins, where the agent noted that for itself and nobody said it.
    pub noted: Option<&'static str>,
    /// The request that stops one, given its session, for a kind whose subagents go on when the turn is cancelled. None when they stop
    /// with it.
    pub stop: Option<&'static str>,
}

/// The method of that request and its parameters.
pub type ReplayWith = fn(&Replay<'_>) -> (&'static str, Value);

/// Which subagent to replay.
pub struct Replay<'a> {
    /// The session that handed out the work, and the subagent, as the agent names them.
    pub root: &'a str,
    pub id: &'a str,
    pub cwd: &'a str,
}

/// What a message says of a subagent.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// It begins. One that began before and ended goes on with more work.
    Began(Began),
    /// A `session/update` of its own.
    Did {
        id: String,
        update: Value,
    },
    Ended {
        id: String,
        how: Ended,
        said: String,
    },
    /// Of a subagent, with nothing in it to show.
    Nothing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Began {
    pub id: String,
    /// The subagent that handed it its work; `None` for the session itself.
    pub parent: Option<String>,
    /// What it is called or works on, in a few words.
    pub name: String,
    /// All it was told, when the agent says it.
    pub prompt: String,
    /// The agent says nothing of it from here on: neither what it does nor how it ends.
    pub untold: bool,
}

janus_base::wire_enum! {
    /// How a subagent ended (`subagent.ended`, `data.state`).
    pub enum Ended {
        Completed = "completed",
        Failed = "failed",
        /// Stopped with the turn, or by the agent that handed out the work.
        Cancelled = "cancelled",
        /// The agent lost it.
        Disconnected = "disconnected",
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn of_another(root: &str, params: &Value) -> Option<String> {
    params["sessionId"].as_str().filter(|id| !id.is_empty() && *id != root).map(str::to_owned)
}

/// An update of another session than `root`'s is one of its subagents'.
fn did(root: &str, method: &str, params: &Value) -> Option<News> {
    let id = of_another(root, params)?;
    Some(if method == "session/update" { News::Did { id, update: params["update"].clone() } } else { News::Nothing })
}

/// Claude Code and Codex, for a client that takes subagents as sessions of their own
/// (`nativeSubagentSessions`).
pub static AIR_CLAUDE: Subagents = Subagents {
    read: air,
    asking: of_another,
    stands_for: |_| false,
    replay: Some(|r| ("_session/read", json!({ "sessionId": r.root, "cwd": r.cwd, "subagentSessionId": r.id }))),
    noted: Some(super::claude_sessions::STOPPED),
    stop: None,
};

pub static AIR_CODEX: Subagents = Subagents {
    read: air,
    asking: of_another,
    // Its `wait` for the agents it spawned.
    stands_for: |call| call["rawInput"]["receiverThreadIds"].is_array(),
    // Sent more work, it goes on under `<thread>:generation:<n>`; the thread is one.
    replay: Some(|r| {
        let thread = r.id.split(":generation:").next().unwrap_or(r.id);
        ("_session/read", json!({ "sessionId": thread, "cwd": r.cwd }))
    }),
    noted: None,
    stop: None,
};

fn air(root: &str, method: &str, params: &Value) -> Option<News> {
    let u = &params["update"];
    match u["sessionUpdate"].as_str().filter(|_| method == "session/update") {
        Some("subagent_spawned") => {
            let (name, task) = (text(&u["name"]), text(&u["task"]));
            Some(News::Began(Began {
                id: text(&u["subagentSessionId"]),
                parent: of_another(root, params),
                name: if name.is_empty() { task } else { name },
                prompt: text(&u["prompt"]),
                untold: false,
            }))
        }
        Some("subagent_state_update") => Some(match u["state"].as_str().and_then(Ended::parse) {
            Some(how) => News::Ended { id: text(&u["subagentSessionId"]), how, said: String::new() },
            None => News::Nothing,
        }),
        // What one left running in the background is followed with the session's (`background::AIR`): it may outlive
        // who started it.
        Some("async_task_spawned" | "async_task_progress" | "async_task_state_update") => None,
        _ => did(root, method, params),
    }
}

/// Grok: what it does comes as another session's updates, its start and end as Grok's own notices of the
/// session that began it.
pub static GROK: Subagents = Subagents {
    read: |root, method, params| {
        let u = &params["update"];
        let id = || text(&u["child_session_id"]);
        match u["sessionUpdate"].as_str().filter(|_| method == "_x.ai/session_notification") {
            Some("subagent_spawned") => Some(News::Began(Began {
                id: id(),
                parent: u["parent_session_id"].as_str().filter(|p| *p != root).map(str::to_owned),
                name: text(&u["description"]),
                ..Began::default()
            })),
            Some("subagent_finished") => {
                let how = u["status"].as_str().and_then(Ended::parse).unwrap_or(Ended::Failed);
                let said = if u["output"].is_string() { &u["output"] } else { &u["error"] };
                Some(News::Ended { id: id(), how, said: text(said) })
            }
            Some("subagent_progress") => Some(News::Nothing),
            _ => did(root, method, params),
        }
    },
    asking: |root, params| {
        let by = params["toolCall"]["_meta"]["x.ai/requestingSessionId"].as_str();
        by.filter(|id| *id != root).map(str::to_owned).or_else(|| of_another(root, params))
    },
    stands_for: |call| call["_meta"]["x.ai/tool"]["name"] == "spawn_subagent",
    replay: Some(load),
    noted: None,
    stop: None,
};

/// OpenCode, for a client that asked for its child sessions (`opencode/child-session-updates`).
pub static OPENCODE: Subagents = Subagents {
    read: |root, method, params| {
        if method != "opencode/session/child_update" {
            return did(root, method, params);
        }
        let id = text(&params["childSessionId"]);
        let title = text(&params["title"]);
        if params["type"] != "status" {
            return Some(News::Did { update: unprefixed(&params["update"], &id, &title), id });
        }
        Some(match params["status"].as_str() {
            // `running` after an end: it was sent more work.
            Some("created" | "running") => News::Began(Began {
                parent: params["parentSessionId"].as_str().filter(|p| *p != root).map(str::to_owned),
                name: title,
                id,
                ..Began::default()
            }),
            Some("interrupted") => News::Ended { id, how: Ended::Cancelled, said: String::new() },
            Some(status) => match Ended::parse(status) {
                Some(how) => News::Ended { id, how, said: String::new() },
                None => News::Nothing,
            },
            None => News::Nothing,
        })
    },
    asking: |_, params| params["toolCall"]["_meta"]["opencode/child-session"]["id"].as_str().map(str::to_owned),
    stands_for: |call| call["name"] == "subagent",
    replay: Some(load),
    noted: None,
    // 2.7.0: `session/cancel` of either session leaves them at work; closing one interrupts it.
    stop: Some("session/close"),
};

/// A child's update without what marks it as a child's: its session before the call's id, its title before
/// the call's.
fn unprefixed(u: &Value, id: &str, title: &str) -> Value {
    let mut u = u.clone();
    for (key, prefix) in [("toolCallId", format!("{id}:")), ("title", format!("{title}: "))] {
        if let Some(rest) = u[key].as_str().and_then(|s| s.strip_prefix(&prefix)) {
            u[key] = json!(rest);
        }
    }
    u
}

fn load(r: &Replay<'_>) -> (&'static str, Value) {
    ("session/load", json!({ "sessionId": r.id, "cwd": r.cwd, "mcpServers": [] }))
}

/// Antigravity says only that it handed the work out. In a mode that asks, the calls its subagents ask
/// about come as the session's own, `<subagent>:<call>`, tied to none it handed out.
pub static ANTIGRAVITY: Subagents = Subagents {
    read: |_, method, params| {
        let u = &params["update"];
        if method != "session/update" || !matches!(u["sessionUpdate"].as_str(), Some("tool_call" | "tool_call_update"))
        {
            return None;
        }
        if let Some(id) = caller(u) {
            return Some(News::Did { id, update: u.clone() });
        }
        (u["name"] == "invoke_subagent" && u["status"] == "completed").then(|| {
            let given = if u["rawInput"].is_object() { &u["rawInput"] } else { &u["args"] };
            News::Began(Began {
                id: text(&u["toolCallId"]),
                name: text(&given["Role"]),
                prompt: text(&given["Prompt"]),
                untold: true,
                ..Began::default()
            })
        })
    },
    asking: |_, params| caller(&params["toolCall"]),
    stands_for: |call| call["name"] == "invoke_subagent",
    replay: None,
    noted: None,
    stop: None,
};

fn caller(call: &Value) -> Option<String> {
    call["toolCallId"].as_str()?.split_once(":call_").map(|(id, _)| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(session: &str, u: Value) -> Value {
        json!({ "sessionId": session, "update": u })
    }

    /// As the runtimes sent them on 2027-01-01 (claude-agent-acp 0.120.1, codex-acp 2.18.0).
    #[test]
    fn claude_and_codex_tell_of_them_as_sessions_of_their_own() {
        let read = |p: &Value| (AIR_CLAUDE.read)("root", "session/update", p);
        let spawned = json!({ "sessionUpdate": "subagent_spawned", "subagentSessionId": "k1", "name": "Count lines",
            "task": "Count them", "prompt": "Count the lines of a.txt" });
        let Some(News::Began(b)) = read(&update("root", spawned.clone())) else { panic!() };
        assert_eq!((b.id.as_str(), b.parent, b.name.as_str(), b.untold), ("k1", None, "Count lines", false));
        // One of its own hands out more: under that one.
        let Some(News::Began(b)) = read(&update("k0", spawned)) else { panic!() };
        assert_eq!(b.parent.as_deref(), Some("k0"));
        let end = |s: &str| {
            read(&update(
                "root",
                json!({ "sessionUpdate": "subagent_state_update", "subagentSessionId": "k1", "state": s }),
            ))
        };
        assert!(matches!(end("cancelled"), Some(News::Ended { how: Ended::Cancelled, .. })));
        assert_eq!(end("running"), Some(News::Nothing));
        let said = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "3" } });
        assert_eq!(read(&update("k1", said.clone())), Some(News::Did { id: "k1".into(), update: said.clone() }));
        assert_eq!(read(&update("root", said)), None, "the session's own");
        assert_eq!((AIR_CLAUDE.asking)("root", &json!({ "sessionId": "k1" })).as_deref(), Some("k1"));
        assert_eq!((AIR_CLAUDE.asking)("root", &json!({ "sessionId": "root" })), None);
        assert!((AIR_CODEX.stands_for)(&json!({ "title": "wait", "rawInput": { "receiverThreadIds": [] } })));
        assert!(!(AIR_CODEX.stands_for)(&json!({ "title": "wait", "rawInput": { "command": "wait" } })));
        let of = |s: &Subagents, id| (s.replay.unwrap())(&Replay { root: "root", id, cwd: "/w" }).1;
        assert_eq!(of(&AIR_CLAUDE, "k1")["subagentSessionId"], "k1");
        assert_eq!(of(&AIR_CODEX, "t1:generation:2")["sessionId"], "t1");
    }

    /// Grok 1.0.122.
    #[test]
    fn grok_says_it_in_notices_of_its_own() {
        let say = |u: Value| (GROK.read)("root", "_x.ai/session_notification", &update("root", u));
        let began = say(json!({ "sessionUpdate": "subagent_spawned", "child_session_id": "k1",
            "parent_session_id": "root", "description": "Echo" }));
        assert_eq!(began, Some(News::Began(Began { id: "k1".into(), name: "Echo".into(), ..Began::default() })));
        let end = say(json!({ "sessionUpdate": "subagent_finished", "child_session_id": "k1", "status": "completed",
            "output": "from-kid" }));
        assert_eq!(end, Some(News::Ended { id: "k1".into(), how: Ended::Completed, said: "from-kid".into() }));
        assert_eq!(say(json!({ "sessionUpdate": "turn_completed" })), None, "the session's own notice");
        let kids = (GROK.read)(
            "root",
            "_x.ai/session_notification",
            &update("k1", json!({ "sessionUpdate": "turn_completed" })),
        );
        assert_eq!(kids, Some(News::Nothing));
        // Handing out the work itself asks too, and then nobody but the session does.
        let by = |id: &str| json!({ "sessionId": "root", "toolCall": { "_meta": { "x.ai/requestingSessionId": id } } });
        assert_eq!((GROK.asking)("root", &by("k1")).as_deref(), Some("k1"));
        assert_eq!((GROK.asking)("root", &by("root")), None);
    }

    /// OpenCode 2.7.0.
    #[test]
    fn opencode_marks_a_childs_calls_with_its_name() {
        let say = |p: Value| (OPENCODE.read)("root", "opencode/session/child_update", &p);
        let child = json!({ "childSessionId": "k1", "parentSessionId": "root", "title": "Run echo" });
        let with = |more: Value| {
            let mut c = child.clone();
            c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            say(c)
        };
        assert!(
            matches!(with(json!({ "type": "status", "status": "created" })), Some(News::Began(b)) if b.parent.is_none())
        );
        assert!(matches!(
            with(json!({ "type": "status", "status": "completed" })),
            Some(News::Ended { how: Ended::Completed, .. })
        ));
        assert_eq!(with(json!({ "type": "status", "status": "idle" })), Some(News::Nothing));
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "k1:call-1", "title": "Run echo: shell" });
        let Some(News::Did { update, .. }) = with(json!({ "type": "update", "update": call })) else { panic!() };
        assert_eq!((update["toolCallId"].as_str(), update["title"].as_str()), (Some("call-1"), Some("shell")));
    }

    /// Antigravity 1.6.7: the calls it asks about for a subagent are not the session's.
    #[test]
    fn antigravity_says_only_that_it_handed_the_work_out() {
        let read = |u: Value| (ANTIGRAVITY.read)("root", "session/update", &update("root", u));
        let handed = |status: &str| {
            read(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call_1", "name": "invoke_subagent",
                "status": status, "args": { "Role": "Counter", "Prompt": "Count" } }))
        };
        assert!(
            matches!(handed("completed"), Some(News::Began(b)) if b.untold && b.name == "Counter" && b.prompt == "Count")
        );
        assert_eq!(handed("failed"), None, "a call that failed shows as one");
        let kids = json!({ "sessionUpdate": "tool_call", "toolCallId": "k1:call_9", "name": "run_command" });
        assert!(matches!(read(kids.clone()), Some(News::Did { id, .. }) if id == "k1"));
        assert_eq!((ANTIGRAVITY.asking)("root", &json!({ "toolCall": kids })).as_deref(), Some("k1"));
        assert_eq!(read(json!({ "sessionUpdate": "tool_call", "toolCallId": "call_2", "name": "run_command" })), None);
    }
}
