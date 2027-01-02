//! Background commands: what an agent started and left running when its turn ended, and the turns it
//! begins by itself once one is done. Each kind tells of them its own way; what it says is read here
//! into `News`, and the session layer acts on that alone (`janus_session::background`).

use serde_json::{Value, json};

/// How a kind runs commands in the background, for one that does.
pub struct Background {
    /// The variable of `Profile::fixed_env` that keeps it from it: dropped for a session that may.
    pub off: Option<&'static str>,
    /// Every session says that Janus follows them, also one that shows none (`Conversant::keeps_background`).
    pub always_told: bool,
    /// Whether the agent tells of them, from its `initialize` answer.
    pub tells: fn(&Value) -> bool,
    /// What a notification (its method and params) says of them.
    pub read: fn(&str, &Value) -> Option<News>,
    /// The request that stops one; none for a kind that has no way to.
    pub stop: Option<StopRequest>,
    /// How a turn it began by itself ends.
    pub own_turn: OwnTurn,
}

/// The request that stops background command `id` of a session, and how its answer says it did.
pub struct StopRequest {
    pub method: &'static str,
    pub params: fn(&str, &str) -> Value,
    pub stopped: fn(&Value) -> bool,
}

/// How a turn the agent began by itself is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnTurn {
    /// The agent says when it begins and when it ends (`News::TurnBegan`, `News::TurnOver`).
    Told,
    /// Whatever it says or does between turns begins one, and it is over once the agent is quiet.
    Quiet,
}

/// What an agent said of its background work.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Started(Started),
    /// The file command `id` writes its output to.
    Writes {
        id: String,
        file: String,
    },
    /// Command `id` is over.
    Ended {
        id: String,
        how: HowEnded,
        output: Option<String>,
        exit: Option<i64>,
    },
    /// The agent began turn `id` by itself, or this update is of that turn.
    TurnBegan {
        id: String,
    },
    /// Turn `id` is over; `answer` has what the agent says it used, as the answer to a prompt would.
    TurnOver {
        id: String,
        answer: Value,
    },
}

/// A command that runs in the background.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Started {
    pub id: String,
    /// The tool call that started it.
    pub call: String,
    /// The command, or what the agent calls it.
    pub command: String,
    pub can_stop: bool,
    /// The file its output goes to, where the agent says.
    pub file: Option<String>,
    /// Its process, for an agent that does not say when it is over.
    pub pid: Option<u32>,
}

janus_base::wire_enum! {
    /// How a background command ended, as `background.ended` records it.
    pub enum HowEnded {
        Completed = "completed",
        Failed = "failed",
        /// The person stopped it, or its agent did.
        Stopped = "stopped",
        /// It is over, and its agent did not say how.
        Over = "over",
        /// Its session closed, and it went with it.
        Closed = "closed",
        /// Janus stopped while it ran.
        Lost = "lost",
    }
}

fn string(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// JetBrains' AIR extension to ACP (`asyncTasks`), which the runtimes of Claude Code and Codex speak.
pub(super) const AIR: Background = Background {
    off: None,
    always_told: false,
    tells: |init| {
        let declared = init.pointer("/_meta/jetbrains/air/capabilities").and_then(Value::as_array);
        declared.is_some_and(|all| all.iter().any(|c| c == "asyncTasks"))
    },
    read: air,
    stop: Some(StopRequest {
        method: "_session/async_task/stop",
        params: |session, id| json!({ "sessionId": session, "asyncTaskId": id }),
        stopped: |answer| answer["stopped"] == true,
    }),
    own_turn: OwnTurn::Told,
};

fn air(method: &str, params: &Value) -> Option<News> {
    let u = &params["update"];
    if method != "session/update" {
        return None;
    }
    let id = string(&u["asyncTaskId"])?;
    let file = string(&u["outputFilePath"]);
    match u["sessionUpdate"].as_str()? {
        "async_task_spawned" => match u["taskType"].as_str()? {
            "turn" => Some(News::TurnBegan { id }),
            // A subagent at work in the background is not a command.
            "shell" | "monitor" => Some(News::Started(Started {
                call: string(&u["toolCallId"]).unwrap_or_default(),
                command: string(&u["name"]).unwrap_or_default(),
                can_stop: u["canStop"] == true,
                file,
                pid: None,
                id,
            })),
            _ => None,
        },
        "async_task_progress" => Some(News::Writes { id, file: file? }),
        "async_task_state_update" => {
            let how = match u["state"].as_str()? {
                "completed" => HowEnded::Completed,
                "failed" => HowEnded::Failed,
                "stopped" => HowEnded::Stopped,
                _ => return None,
            };
            Some(News::Ended { id, how, output: None, exit: None })
        }
        _ => None,
    }
}

/// What Grok calls the turn it begins by itself: once a background command or a subagent is done, this and the id of
/// that (never one it had before); on what a command it watches (`monitor`) wrote, this and an id of its own.
const GROK_TURNS: [&str; 3] = ["task-completed-", "subagent-completed-", "notifications-"];

fn groks_own(turn: &str) -> bool {
    GROK_TURNS.iter().any(|of| turn.starts_with(of))
}

/// Grok tells of them in notifications of its own (`_x.ai/…`).
pub(super) const GROK: Background = Background {
    off: None,
    always_told: false,
    tells: |_| true,
    read: grok,
    stop: Some(StopRequest {
        method: "_x.ai/task/kill",
        params: |session, id| json!({ "sessionId": session, "taskId": id }),
        stopped: |answer| {
            let outcome = answer.pointer("/result/outcome").unwrap_or(&answer["outcome"]);
            matches!(outcome.as_str(), Some("killed" | "already_exited"))
        },
    }),
    own_turn: OwnTurn::Told,
};

fn grok(method: &str, params: &Value) -> Option<News> {
    let u = &params["update"];
    match method {
        "session/update" => {
            let id = params.pointer("/_meta/promptId").and_then(Value::as_str)?;
            groks_own(id).then(|| News::TurnBegan { id: id.to_owned() })
        }
        "_x.ai/task_backgrounded" => Some(News::Started(Started {
            id: string(&u["task_id"])?,
            call: string(&u["tool_call_id"]).unwrap_or_default(),
            command: string(&u["command"]).unwrap_or_default(),
            can_stop: true,
            file: string(&u["output_file"]),
            pid: None,
        })),
        "_x.ai/task_completed" => {
            let task = &u["task_snapshot"];
            let exit = task["exit_code"].as_i64();
            let how = match exit {
                _ if task["explicitly_killed"] == true => HowEnded::Stopped,
                Some(0) => HowEnded::Completed,
                _ => HowEnded::Failed,
            };
            Some(News::Ended { id: string(&task["task_id"])?, how, output: string(&task["output"]), exit })
        }
        "_x.ai/session_notification" if u["sessionUpdate"] == "turn_completed" => {
            let id = string(&u["prompt_id"]).filter(|id| groks_own(id))?;
            Some(News::TurnOver { id, answer: json!({ "_meta": { "usage": u["usage"] } }) })
        }
        _ => None,
    }
}

/// OpenCode says that a command went to the background in the call that started it, and nothing when it is
/// over; it then goes on by itself, with no mark of where that turn begins or ends.
pub(super) const OPENCODE: Background =
    Background { off: None, always_told: false, tells: |_| true, read: opencode, stop: None, own_turn: OwnTurn::Quiet };

fn opencode(method: &str, params: &Value) -> Option<News> {
    let u = &params["update"];
    let shell = &u["rawOutput"]["metadata"];
    if method != "session/update" || u["sessionUpdate"] != "tool_call_update" || shell["status"] != "running" {
        return None;
    }
    let said = u.pointer("/content/0/content/text").and_then(Value::as_str).unwrap_or_default();
    Some(News::Started(Started {
        id: string(&shell["shellID"])?,
        call: string(&u["toolCallId"])?,
        command: string(&u["rawInput"]["command"]).unwrap_or_default(),
        can_stop: false,
        // The file is named in words only; without it the row goes without output.
        file: said.lines().find_map(|l| l.strip_prefix("Output is streaming to: ")).map(|p| p.trim().to_owned()),
        pid: shell["pid"].as_u64().and_then(|p| u32::try_from(p).ok()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air_says(update: Value) -> Option<News> {
        (AIR.read)("session/update", &json!({ "sessionId": "s", "update": update }))
    }

    /// As Claude Code 0.120.1 and Codex 2.18.0 send them.
    #[test]
    fn air_tells_of_commands_and_of_its_own_turns() {
        let spawned = json!({ "sessionUpdate": "async_task_spawned", "asyncTaskId": "b1", "name": "Sleep",
            "taskType": "shell", "canStop": true, "toolCallId": "toolu_1" });
        let Some(News::Started(s)) = air_says(spawned.clone()) else { panic!() };
        assert_eq!((s.id.as_str(), s.call.as_str(), s.can_stop, s.file), ("b1", "toolu_1", true, None));
        let mut agent = spawned.clone();
        agent["taskType"] = json!("subagent");
        assert_eq!(air_says(agent), None, "a subagent is not a command");
        let mut turn = spawned;
        turn["taskType"] = json!("turn");
        assert_eq!(air_says(turn), Some(News::TurnBegan { id: "b1".into() }));
        let writes = json!({ "sessionUpdate": "async_task_progress", "asyncTaskId": "b1", "outputFilePath": "/t/b1" });
        assert_eq!(air_says(writes), Some(News::Writes { id: "b1".into(), file: "/t/b1".into() }));
        let over = json!({ "sessionUpdate": "async_task_state_update", "asyncTaskId": "b1", "state": "stopped" });
        let stopped = News::Ended { id: "b1".into(), how: HowEnded::Stopped, output: None, exit: None };
        assert_eq!(air_says(over), Some(stopped));
        assert!((AIR.tells)(&json!({ "_meta": { "jetbrains": { "air": { "capabilities": ["asyncTasks"] } } } })));
        assert!(!(AIR.tells)(&json!({ "_meta": { "jetbrains": { "air": { "capabilities": ["planFile"] } } } })));
    }

    /// As Grok 1.0.122 sends them.
    #[test]
    fn grok_tells_of_commands_and_of_its_own_turns() {
        let says = |method: &str, params: Value| (GROK.read)(method, &params);
        let Some(News::Started(s)) = says(
            "_x.ai/task_backgrounded",
            json!({ "update": { "task_id": "t1", "tool_call_id": "c1", "command": "sleep 9", "output_file": "/o" } }),
        ) else {
            panic!()
        };
        assert_eq!((s.id.as_str(), s.command.as_str(), s.file.as_deref()), ("t1", "sleep 9", Some("/o")));
        let over = |exit: Value, killed: bool| {
            let task = json!({ "task_id": "t1", "output": "a\n", "exit_code": exit, "explicitly_killed": killed });
            match says("_x.ai/task_completed", json!({ "update": { "task_snapshot": task } })) {
                Some(News::Ended { how, output, .. }) => (how, output),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(over(json!(0), false), (HowEnded::Completed, Some("a\n".into())));
        assert_eq!(over(json!(2), false).0, HowEnded::Failed);
        assert_eq!(over(Value::Null, true).0, HowEnded::Stopped);
        let chunk = |prompt: &str| json!({ "_meta": { "promptId": prompt }, "update": {} });
        let began = News::TurnBegan { id: "task-completed-t1".into() };
        assert_eq!(says("session/update", chunk("task-completed-t1")), Some(began));
        let of_subagent = News::TurnBegan { id: "subagent-completed-k1".into() };
        assert_eq!(says("session/update", chunk("subagent-completed-k1")), Some(of_subagent));
        let of_monitor = News::TurnBegan { id: "notifications-n1".into() };
        assert_eq!(says("session/update", chunk("notifications-n1")), Some(of_monitor));
        assert_eq!(says("session/update", chunk("5d3aea66")), None, "a turn Janus asked for");
        let done = |prompt: &str| {
            let usage = json!({ "inputTokens": 100, "outputTokens": 5, "totalTokens": 105, "cachedReadTokens": 40 });
            let update = json!({ "sessionUpdate": "turn_completed", "prompt_id": prompt, "usage": usage });
            says("_x.ai/session_notification", json!({ "update": update }))
        };
        let Some(News::TurnOver { answer, .. }) = done("task-completed-t1") else { panic!() };
        let used = crate::kinds::AgentKind::Grok.profile().turn_usage.unwrap()(&answer).unwrap().models.remove(0).1;
        assert_eq!((used.input, used.output), (Some(60), Some(5)), "read as the answer to a prompt");
        assert_eq!(done("5d3aea66"), None, "the prompt's own answer says it");
        assert!((GROK.stop.as_ref().unwrap().stopped)(&json!({ "result": { "outcome": "killed" } })));
        assert!(!(GROK.stop.as_ref().unwrap().stopped)(&json!({ "result": { "outcome": "not_found" } })));
    }

    /// As OpenCode 2.7.0 sends it.
    #[test]
    fn opencode_tells_of_a_command_in_its_call() {
        let call = |status: &str| {
            let said = "Command moved to the background (shell ID: sh_1).\nPID: 7\nOutput is streaming to: /o/sh_1.out";
            json!({ "update": { "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed",
                "content": [{ "type": "content", "content": { "type": "text", "text": said } }],
                "rawOutput": { "metadata": { "status": status, "shellID": "sh_1", "pid": 7 } } } })
        };
        let Some(News::Started(s)) = (OPENCODE.read)("session/update", &call("running")) else { panic!() };
        assert_eq!(
            (s.id.as_str(), s.pid, s.file.as_deref(), s.can_stop),
            ("sh_1", Some(7), Some("/o/sh_1.out"), false)
        );
        assert_eq!((OPENCODE.read)("session/update", &call("completed")), None, "an ordinary command");
    }
}
