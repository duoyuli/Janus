//! What a person sees of an ACP session beside the agent's words, so a session in Janus reads
//! like the coding agent itself: its thinking, its plan, the tools still running and the files
//! they changed, the commands and modes it offers, and how much of its context it has used.
//! Each session update becomes an event (or nothing, when it repeats what was already said);
//! `Sessions::on_update` only calls in here.

use crate::member::Member;
use crate::watch::CallsOut;
use janus_agents::kinds::AgentKind;
use janus_base::sys::RealPath;
use janus_base::wire_enum;
use janus_base::zh;
use janus_model::record::events::EventKind;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

/// One turn's running state: tool calls under way, thought not yet shown, and what was last
/// reported, so an unchanged plan, or a library skill read again, is not recorded again. The
/// command list is the session's, not the turn's (`commands`).
#[derive(Default)]
pub struct Turn {
    pub tools: HashMap<String, Value>,
    /// When each call was first reported (ms), for how long it took.
    pub started: HashMap<String, i64>,
    pub(crate) last_status: i64,
    pub thought: Thought,
    pub skills_read: std::collections::HashSet<String>,
    /// The live preview (`session::live`): when the last frame went out, whether text or
    /// thought arrived since, and the running tool calls that moved since.
    pub(crate) live_at: i64,
    pub(crate) live_said: bool,
    pub(crate) live_tools: std::collections::BTreeSet<String>,
    plan: String,
    /// The failed model request the agent is trying again, until it gets on with its work.
    pub(crate) retrying: Option<janus_agents::kinds::Retrying>,
}

impl Turn {
    /// What the calls still out come to; `sleeps` tells one the lead sleeps in.
    pub(crate) fn calls_out(&self, sleeps: impl Fn(&Value) -> bool) -> CallsOut {
        match self.tools.values().any(sleeps) {
            true => CallsOut::Sleep,
            false if self.tools.is_empty() => CallsOut::Nothing,
            false => CallsOut::Work,
        }
    }
}

/// An event to record: kind, one-line text, data.
pub type Shown = (EventKind, String, Value);

/// Fold one `tool_call` or `tool_call_update` into the call as it stands. A field the update
/// leaves out keeps its value (ACP); `_meta` merges as a JSON merge patch (RFC 7396): what it
/// does not name stays, a key set to `null` goes, an object merges key by key, anything else
/// replaces. Command output sent in pieces (`terminal_output_delta`) adds to the output so far,
/// kept as `terminal_output`, which a whole `terminal_output` replaces.
// @project-doc docs/interfaces/20261031-acp_integration.md#session_view
pub(crate) fn merge_call(call: &mut Value, u: &Value) {
    for key in ["title", "kind", "rawInput", "rawOutput", "content", "status", "locations"] {
        if !u[key].is_null() {
            call[key] = u[key].clone();
        }
    }
    let Some(meta) = u.get("_meta").filter(|m| m.is_object()) else { return };
    let mut patch = meta.clone();
    let delta = patch.as_object_mut().and_then(|m| m.remove("terminal_output_delta"));
    merge_patch(&mut call["_meta"], &patch);
    if let Some(piece) = delta.as_ref().and_then(|d| d["data"].as_str()) {
        let out = &mut call["_meta"]["terminal_output"];
        let so_far = out["data"].as_str().unwrap_or_default();
        out["data"] = json!(format!("{so_far}{piece}"));
    }
}

/// RFC 7396: apply `patch` to `target`.
fn merge_patch(target: &mut Value, patch: &Value) {
    let Some(fields) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let into = target.as_object_mut().unwrap();
    for (k, v) in fields {
        if v.is_null() {
            into.remove(k);
        } else {
            merge_patch(into.entry(k.clone()).or_insert(Value::Null), v);
        }
    }
}

/// The agent's thinking not yet on record, and when its first piece came (ms), for how long it
/// thought.
#[derive(Default)]
pub struct Thought {
    text: String,
    since: i64,
}

impl Thought {
    pub fn push(&mut self, piece: &str, now: i64) {
        if self.text.is_empty() {
            self.since = now;
        }
        self.text.push_str(piece);
    }

    /// The thinking so far and how long it went on until `now` (ms), leaving nothing.
    pub fn take(&mut self, now: i64) -> (String, i64) {
        (std::mem::take(&mut self.text), (now - self.since).max(0))
    }
}

impl std::ops::Deref for Thought {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

/// The updates that are neither the agent's text nor a tool call.
pub(crate) fn event_for(u: &Value, turn: &mut Turn) -> Option<Shown> {
    match u["sessionUpdate"].as_str()? {
        "agent_thought_chunk" => {
            if let Some(t) = u["content"]["text"].as_str() {
                turn.thought.push(t, janus_base::util::now_ms());
            }
            None
        }
        "plan" => {
            let entries: Vec<Value> = u["entries"]
                .as_array()?
                .iter()
                .map(|e| json!({ "content": e["content"], "status": e["status"].as_str().unwrap_or("pending"), "priority": e["priority"] }))
                .collect();
            let key = serde_json::to_string(&entries).ok()?;
            if key == turn.plan {
                return None;
            }
            turn.plan = key;
            let done = entries.iter().filter(|e| e["status"] == "completed").count();
            Some((EventKind::MemberPlan, format!("计划：{done}/{} 完成", entries.len()), json!({ "entries": entries })))
        }
        "current_mode_update" => {
            let mode = u["currentModeId"].as_str()?;
            Some((
                EventKind::SessionControl,
                zh!("模式切换为 {mode}"),
                json!({ "id": "mode", "value": mode, "via": "mode" }),
            ))
        }
        "config_option_update" => {
            let controls =
                janus_agents::session_options::session_options(&json!({ "configOptions": u["configOptions"] }));
            Some((EventKind::SessionControls, "会话选项已更新".into(), controls))
        }
        // Something the agent tells the person beside its work (an integration unavailable, a
        // fallback): a line in the session, not part of what the agent is told.
        "notice" => {
            let title = u["title"].as_str().map(str::trim).filter(|t| !t.is_empty())?;
            let description = u["description"].as_str().map(str::trim).filter(|t| !t.is_empty());
            Some((
                EventKind::SessionNotice,
                janus_base::text::clip(title, 80),
                json!({ "severity": u["severity"], "title": title, "description": description }),
            ))
        }
        "usage_update" => Some((
            EventKind::SessionUsage,
            String::new(),
            json!({ "used": u["used"], "size": u["size"], "cost": u["cost"] }),
        )),
        _ => None,
    }
}

/// The commands a session offers now (`available_commands_update`), as `session.commands`. They
/// come whenever the agent likes (after the session opens or loads, between turns as its skills
/// change), so the caller keeps the last one it recorded for the session and records only a
/// change (`Sessions::record_commands`).
pub fn commands(u: &Value) -> Option<Shown> {
    if u["sessionUpdate"] != "available_commands_update" {
        return None;
    }
    let commands: Vec<Value> = u["availableCommands"]
        .as_array()?
        .iter()
        .filter_map(|c| {
            let name = c["name"].as_str()?.trim_start_matches('/');
            // The official runtimes mark a skill's command for AIR clients, which Janus is.
            let skill = c["_meta"]["jetbrains"]["air"]["kind"] == "skill";
            Some(json!({ "name": name, "description": c["description"], "hint": c["input"]["hint"], "skill": skill }))
        })
        .collect();
    Some((EventKind::SessionCommands, format!("可用命令 {} 个", commands.len()), json!({ "commands": commands })))
}

/// The tokens one finished turn used, from the `session/prompt` response. ACP's `usage` is the
/// work of this prompt alone (the Claude Code and Codex runtimes start it again at every prompt),
/// so the usage ledger adds the turns of a session up. `_meta.quota.model_usage`, which both
/// runtimes send in the same shape, also counts subagents and compaction that `usage` leaves out;
/// its rows are kept per model as `models` and the ledger prefers them. Grok says it in a place and
/// shape of its own (`Profile::turn_usage`).
pub(crate) fn prompt_usage(kind: AgentKind, res: &Value) -> Option<Shown> {
    if let Some(read) = kind.profile().turn_usage {
        return Some((EventKind::SessionUsage, String::new(), read(res)?));
    }
    let usage = res.get("usage").filter(|u| u.is_object());
    let models: Vec<Value> = res
        .pointer("/_meta/quota/model_usage")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let mut counts = token_counts(row.get("token_count").filter(|c| c.is_object())?);
            counts["model"] = row["model"].clone();
            Some(counts)
        })
        .collect();
    if usage.is_none() && models.is_empty() {
        return None;
    }
    let mut data = token_counts(usage.unwrap_or(&Value::Null));
    if !models.is_empty() {
        data["models"] = json!(models);
    }
    Some((EventKind::SessionUsage, String::new(), data))
}

/// One block of token counts under the ACP names; a count the agent did not report stays `null`.
/// `_meta.quota` spells cache reads `cachedInputTokens`, cache writes `cachedWriteTokens` (Claude
/// Code) or `cacheWriteInputTokens` (Codex), and reasoning `reasoningOutputTokens`.
fn token_counts(c: &Value) -> Value {
    let pick = |names: &[&str]| names.iter().find_map(|n| c[*n].as_i64());
    janus_agents::usage::Tokens {
        input: pick(&["inputTokens"]),
        output: pick(&["outputTokens"]),
        total: pick(&["totalTokens"]),
        cached_read: pick(&["cachedReadTokens", "cachedInputTokens"]),
        cached_write: pick(&["cachedWriteTokens", "cacheWriteInputTokens"]),
        thought: pick(&["thoughtTokens", "reasoningOutputTokens"]),
    }
    .write()
}

wire_enum! {
    /// Why an agent ended a turn before it was done, when the person should hear of it
    /// (`turn.stopped`, `data.reason`): the ACP `stopReason`s besides `end_turn` and `cancelled`.
    pub enum StopReason {
        /// The reply ran into the model's output limit.
        MaxTokens = "max_tokens",
        /// The turn ran into the agent's limit of model requests.
        MaxTurnRequests = "max_turn_requests",
        /// The agent refused to go on.
        Refusal = "refusal",
    }
}

/// A turn the agent ended short of done (`StopReason`), from the `session/prompt` response: the
/// conversation says so and what the person can do next.
pub(crate) fn stopped_short(res: &Value) -> Option<Shown> {
    let why = StopReason::parse(res["stopReason"].as_str()?)?;
    let text = match why {
        StopReason::MaxTokens => "回复到了长度上限，停在半截",
        StopReason::MaxTurnRequests => "这一轮的步数到了上限",
        StopReason::Refusal => "Agent 拒绝了这个请求",
    };
    Some((EventKind::TurnStopped, text.into(), json!({ "reason": why })))
}

/// A tool call the agent just started, shown while it runs; `input` is its summary. One of an MCP
/// server says whose, as the finished call does (`own_server` as there). `live` tells it from a call of Janus's own tools;
/// the `tool.call` of the same `callId` takes its place.
pub(crate) fn tool_started(id: &str, entry: &Value, input: &str, own_server: &str) -> Value {
    let mut data = json!({ "callId": id, "tool": entry["kind"].as_str().unwrap_or("tool"), "input": input, "status": entry["status"].as_str().unwrap_or("pending"), "live": true });
    if let Some(mcp) = crate::calls::whose(entry, own_server) {
        data["mcp"] = mcp;
    }
    data
}

/// The file changes a tool call reported (`diff` content), each side capped so one big rewrite
/// does not swell the log.
pub fn diffs(entry: &Value) -> Vec<Value> {
    const CAP: usize = 12_000;
    let cap = |s: &str| {
        if s.len() <= CAP {
            return s.to_string();
        }
        let end = (0..=CAP).rev().find(|i| s.is_char_boundary(*i)).unwrap_or(0);
        format!("{}\n…", &s[..end])
    };
    entry["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "diff")
        .map(|c| json!({ "path": c["path"], "old": c["oldText"].as_str().map(cap), "new": cap(c["newText"].as_str().unwrap_or_default()) }))
        .collect()
}

/// The session's controls as it opened, with what Janus applied for the employee: the model, the
/// reasoning effort and the other selects (a permission mode among them), each with its current
/// value. The app offers them for switching while the session is open.
pub fn controls(session: &Value, member: &Member, applied: &Value) -> Value {
    let mut c = janus_agents::session_options::session_options(session);
    janus_agents::session_options::add_opening_mode(&mut c, member.kind, &member.session);
    for cat in ["model", "effort"] {
        if !c[cat].is_null() && !applied[cat].is_null() {
            c[cat]["current"] = applied[cat].clone();
        }
    }
    if let Some(list) = c["controls"].as_array_mut() {
        for x in list {
            let id = x["id"].as_str().unwrap_or_default().to_string();
            if let Some(v) = applied["controls"].get(&id).filter(|v| !v.is_null()) {
                x["current"] = v.clone();
            }
        }
    }
    c
}

/// Files the person mentioned as `@path` in a message, inside the working directory, as ACP resource
/// links: every agent takes them, and reads the file itself.
pub(crate) fn resource_links(text: &str, cwd: &Path) -> Vec<Value> {
    let Ok(root) = cwd.real_path() else { return vec![] };
    let mut out: Vec<Value> = vec![];
    for word in text.split_whitespace() {
        let Some(p) = word.strip_prefix('@') else { continue };
        let p = p.trim_end_matches([',', '.', ';', ':', ')', '，', '。', '；', '：', '）']);
        let p = janus_base::paths::read(p);
        if p.is_empty() || p.starts_with('/') || Path::new(&p).is_absolute() || p.split('/').any(|s| s == "..") {
            continue;
        }
        let Ok(full) = root.join(&p).real_path() else { continue };
        if !full.starts_with(&root) || !full.is_file() {
            continue;
        }
        let uri = janus_base::paths::file_url(&full);
        if out.iter().any(|x| x["uri"] == uri.as_str()) {
            continue;
        }
        out.push(json!({ "type": "resource_link", "uri": uri, "name": p }));
    }
    out
}

/// The files of each working directory the composer's `@` menu searched lately (`Sessions::files`), kept for
/// `FileIndex::FRESH`: a draft asks again at every pause in typing, and listing a big repository
/// each time (`git ls-files`) and lowering every path cost more than the search itself.
#[derive(Default)]
pub struct FileIndex(std::sync::Mutex<HashMap<std::path::PathBuf, (std::time::Instant, Listing)>>);

/// A working directory's paths, each with its lowercase form.
type Listing = std::sync::Arc<Vec<(String, String)>>;

impl FileIndex {
    /// How long a listing stands for the working directory: agents add files as they work.
    pub(crate) const FRESH: std::time::Duration = std::time::Duration::from_secs(3);

    /// Files in the working directory `cwd` whose path contains `q`, for the `@` menu: Git's tracked
    /// and untracked (not ignored) files, through the read-only probe.
    pub fn search(&self, cwd: &Path, q: &str, limit: usize) -> Vec<String> {
        search(&self.files(cwd), q, limit)
    }

    /// The listing of `cwd`, listed again once it is `FRESH` no more. The lock is held only to look
    /// it up and to keep a new one: listing a big repository must not hold up another working directory's
    /// ask. A listing that failed is not kept.
    fn files(&self, cwd: &Path) -> Listing {
        {
            let mut kept = self.0.lock().unwrap();
            kept.retain(|_, (at, _)| at.elapsed() < Self::FRESH);
            if let Some((_, files)) = kept.get(cwd) {
                return files.clone();
            }
        }
        let Some(listed) = janus_base::git::files(cwd, &["ls-files", "--cached", "--others", "--exclude-standard"])
        else {
            return Listing::default();
        };
        let files: Listing =
            std::sync::Arc::new(listed.into_iter().map(|p| (p.to_lowercase(), p)).map(|(low, p)| (p, low)).collect());
        self.0.lock().unwrap().insert(cwd.to_path_buf(), (std::time::Instant::now(), files.clone()));
        files
    }
}

/// The paths of `files` (each with its lowercase form) that contain `q`, the file named `q…` and
/// shorter paths first: the file named is more likely than one deep under a same-named folder.
fn search(files: &[(String, String)], q: &str, limit: usize) -> Vec<String> {
    let q = janus_base::paths::slashed(q).to_lowercase();
    let mut hits: Vec<&(String, String)> = files.iter().filter(|(_, low)| low.contains(&q)).collect();
    hits.sort_by_key(|(path, low)| (!low.rsplit('/').next().unwrap_or(low).starts_with(&q), path.len()));
    hits.dedup();
    hits.into_iter().take(limit).map(|(path, _)| path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `@` menu finds paths in any case, the file named so first, then shorter paths, at most
    /// `limit`.
    #[test]
    fn the_at_menu_finds_files_by_name_first() {
        let files: Vec<(String, String)> =
            ["src/Ledger/models.py", "ledger.md", "docs/old/ledger/notes.md", "tests/test_api.py"]
                .iter()
                .map(|p| (p.to_string(), p.to_lowercase()))
                .collect();
        assert_eq!(search(&files, "LEDGER", 10), ["ledger.md", "src/Ledger/models.py", "docs/old/ledger/notes.md"]);
        assert_eq!(search(&files, "ledger", 1), ["ledger.md"]);
        assert!(search(&files, "nothing", 10).is_empty());
    }

    /// It lists each file under its own name, whatever is in it.
    #[test]
    fn the_at_menu_names_files_as_they_are() {
        let dir = janus_base::testkit::scratch::dir("at-menu-names");
        janus_base::testkit::git(&dir, &["init", "-q"]);
        let names = ["预算.py", "预 算.md", "预\"算.md"].map(janus_base::testkit::system::odd);
        for name in &names {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let index = FileIndex::default();
        assert_eq!(index.search(&dir, "预", 10), names);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn updates_become_events_once() {
        let mut t = Turn::default();
        let plan = json!({ "sessionUpdate": "plan", "entries": [{ "content": "读代码", "status": "completed", "priority": "high" }, { "content": "改代码", "status": "in_progress" }] });
        let (kind, text, data) = event_for(&plan, &mut t).unwrap();
        assert_eq!((kind.as_str(), text.as_str()), ("member.plan", "计划：1/2 完成"));
        assert_eq!(data["entries"][1]["status"], "in_progress");
        assert!(event_for(&plan, &mut t).is_none(), "an unchanged plan is not recorded again");
        let cmds = json!({ "sessionUpdate": "available_commands_update", "availableCommands": [{ "name": "/compact", "description": "压缩上下文" }, { "name": "review", "description": "审查", "input": { "hint": "目标" }, "_meta": { "jetbrains": { "air": { "kind": "skill" } } } }] });
        assert!(event_for(&cmds, &mut t).is_none(), "the commands are the session's (`commands`)");
        let (kind, _, data) = commands(&cmds).unwrap();
        assert_eq!(kind.as_str(), "session.commands");
        assert_eq!(data["commands"][0]["name"], "compact");
        assert_eq!(data["commands"][1]["hint"], "目标");
        assert_eq!(
            (data["commands"][0]["skill"].clone(), data["commands"][1]["skill"].clone()),
            (json!(false), json!(true)),
            "skills are marked"
        );
        assert!(
            event_for(
                &json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "想一想" } }),
                &mut t
            )
            .is_none()
        );
        assert_eq!(&*t.thought, "想一想");
        let (kind, _, data) =
            event_for(&json!({ "sessionUpdate": "current_mode_update", "currentModeId": "plan" }), &mut t).unwrap();
        assert_eq!((kind.as_str(), &data["value"]), ("session.control", &json!("plan")));
    }

    /// `_meta` merges as a patch: what an update leaves out stays, `null` clears it; command
    /// output sent in pieces adds up, and a whole output replaces it.
    #[test]
    fn a_calls_meta_merges_and_its_output_adds_up() {
        let mut call = json!({});
        merge_call(
            &mut call,
            &json!({ "title": "ls", "status": "in_progress", "_meta": {
            "claudeCode": { "toolName": "Bash" }, "jetbrains": { "air": { "commandTitle": "List files" } }, "terminal_info": { "terminal_id": "t" } } }),
        );
        merge_call(&mut call, &json!({ "_meta": { "terminal_output_delta": { "terminal_id": "t", "data": "a\n" } } }));
        merge_call(&mut call, &json!({ "_meta": { "terminal_output_delta": { "terminal_id": "t", "data": "b\n" } } }));
        merge_call(
            &mut call,
            &json!({ "status": "completed", "_meta": { "claudeCode": { "toolName": "Bash", "nonExecutionKind": "x" },
            "terminal_info": null, "terminal_exit": { "exit_code": 1 } } }),
        );
        assert_eq!(
            (call["title"].as_str(), call["status"].as_str()),
            (Some("ls"), Some("completed")),
            "a field left out stays"
        );
        let meta = &call["_meta"];
        assert_eq!(meta["jetbrains"]["air"]["commandTitle"], "List files", "a key left out stays");
        assert_eq!(meta["terminal_output"]["data"], "a\nb\n", "pieces add up");
        assert!(
            meta.get("terminal_info").is_none() && meta.get("terminal_output_delta").is_none(),
            "null clears a key"
        );
        assert_eq!(
            (meta["claudeCode"]["nonExecutionKind"].as_str(), meta["terminal_exit"]["exit_code"].as_i64()),
            (Some("x"), Some(1))
        );
        merge_call(&mut call, &json!({ "_meta": { "terminal_output": { "data": "all\n" } } }));
        assert_eq!(call["_meta"]["terminal_output"]["data"], "all\n", "a whole output replaces");
    }

    #[test]
    fn prompt_usage_keeps_every_count_and_the_quota_by_model() {
        assert!(prompt_usage(AgentKind::Claude, &json!({ "stopReason": "end_turn" })).is_none());
        assert!(
            prompt_usage(AgentKind::Claude, &json!({ "stopReason": "end_turn", "usage": null })).is_none(),
            "Codex sends null when it has no count"
        );
        let (kind, _, data) = prompt_usage(
            AgentKind::Claude,
            &json!({ "usage": { "inputTokens": 10, "outputTokens": 2, "totalTokens": 12 } }),
        )
        .unwrap();
        assert_eq!(kind.as_str(), "session.usage");
        assert_eq!(
            (data["totalTokens"].as_i64(), data["cachedWriteTokens"].is_null()),
            (Some(12), true),
            "a missing count is null, not 0"
        );
        assert!(data.get("models").is_none());
        // The Claude Code runtime: `usage` is the main loop; the quota rows add a subagent.
        let claude = json!({
            "stopReason": "end_turn",
            "usage": { "inputTokens": 1200, "outputTokens": 300, "cachedReadTokens": 5000, "cachedWriteTokens": 100, "totalTokens": 6600 },
            "_meta": { "quota": {
                "token_count": { "totalTokens": 6600, "inputTokens": 1200, "cachedInputTokens": 5000, "cachedWriteTokens": 100, "outputTokens": 300, "reasoningOutputTokens": 0 },
                "model_usage": [
                    { "model": "claude-opus", "token_count": { "totalTokens": 6600, "inputTokens": 1200, "cachedInputTokens": 5000, "cachedWriteTokens": 100, "outputTokens": 300, "reasoningOutputTokens": 0 } },
                    { "model": "claude-haiku", "token_count": { "totalTokens": 900, "inputTokens": 800, "cachedInputTokens": 0, "cachedWriteTokens": 0, "outputTokens": 100, "reasoningOutputTokens": 0 } }
                ]
            } }
        });
        let (_, _, data) = prompt_usage(AgentKind::Claude, &claude).unwrap();
        assert_eq!((data["cachedReadTokens"].as_i64(), data["cachedWriteTokens"].as_i64()), (Some(5000), Some(100)));
        assert_eq!(data["models"].as_array().unwrap().len(), 2);
        assert_eq!(
            (data["models"][1]["model"].as_str(), data["models"][1]["totalTokens"].as_i64()),
            (Some("claude-haiku"), Some(900))
        );
        assert_eq!(
            data["models"][0]["cachedReadTokens"].as_i64(),
            Some(5000),
            "cachedInputTokens is read as cache reads"
        );
        // Codex spells cache writes and reasoning its own way; `usage` may be null while the quota has rows.
        let codex = json!({ "usage": null, "_meta": { "quota": { "token_count": null, "model_usage": [
            { "model": "gpt-5", "token_count": { "totalTokens": 3000, "inputTokens": 500, "cachedInputTokens": 2000, "cacheWriteInputTokens": 0, "outputTokens": 500, "reasoningOutputTokens": 200 } }
        ] } } });
        let (_, _, data) = prompt_usage(AgentKind::Claude, &codex).unwrap();
        assert!(data["totalTokens"].is_null());
        assert_eq!(
            (data["models"][0]["thoughtTokens"].as_i64(), data["models"][0]["cachedWriteTokens"].as_i64()),
            (Some(200), Some(0))
        );
    }

    #[test]
    fn diffs_and_mentions() {
        let file = janus_base::testkit::system::whole("/w/a.rs");
        let entry = json!({ "content": [{ "type": "diff", "path": file, "oldText": "a", "newText": "b" }, { "type": "content", "content": { "type": "text", "text": "x" } }] });
        assert_eq!(diffs(&entry), vec![json!({ "path": file, "old": "a", "new": "b" })]);
        let dir = janus_base::testkit::scratch::dir("acp-view");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "").unwrap();
        let links = resource_links("看一下 @src/main.rs， 还有 @missing.rs 和 @../etc/passwd @src/main.rs", &dir);
        assert_eq!(links.len(), 1, "{links:?}");
        assert_eq!(links[0]["name"], "src/main.rs");
        assert!(links[0]["uri"].as_str().unwrap().ends_with("/src/main.rs"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
