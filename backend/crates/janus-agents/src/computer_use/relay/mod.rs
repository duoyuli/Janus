//! The MCP server Codex operates a Windows computer through, one for each session, at an address of its own beside
//! Janus's other servers (`Served`). It gives the program's operations as tools (`tools`), passes each call on to
//! OpenAI's program (`helper`) and what comes of it back. It decides nothing itself:
//!
//! - whether an app may be operated is asked of Codex each time the program asks, and Codex answers by the
//!   session's permission mode or has the person asked;
//! - each request says which turn of which session it is of, as Codex says it of the call, and a call that does
//!   not is turned away: the program holds the person's Esc against the turn it stopped, and without one it
//!   would go on at the next call.
//!
//! What OpenAI's own client does between Codex and the program is done here the same way. Janus starts the program, not
//! Codex: Codex ends all that comes of a server it started with the session, which would close the apps the person
//! has open by then and lose what is not saved, and it would give those apps the agent's folders for the person's.

mod helper;
#[cfg(test)]
mod tests;
mod tools;

use anyhow::{Context, Result, bail};
use helper::{Answer, Helper};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// The variable that names the `codex` the program asks for the person's policies and sign-in.
pub const CODEX: &str = "CODEX_CLI_PATH";

/// How long the program is left at the turn it served last once no call comes: it then lets go of the screen,
/// where it says that it is in use. A later call of the same turn takes it up again.
const LET_GO_AFTER: Duration = Duration::from_secs(30);

/// While a question is open, how often it is looked whether anybody still waits for its call.
const STILL_WAITED_FOR: Duration = Duration::from_secs(1);

/// What the model is told when the person pressed Esc.
const STOPPED: &str = "Computer Use was stopped by the user with the physical Escape key. Stop your work, do not call \
    further Computer Use tools in this turn, and send a final message noting that the user stopped Computer Use.";

/// What the program says when it did not get to watch for windows as it started, which happens now and then. It says so
/// before it does anything, and goes on saying it for as long as it runs; another start of it works.
const NOT_READY: &str = "handler did not become ready";

/// How many times one call starts the program anew over that.
const NEW_STARTS: u32 = 2;

/// What the program says of a page in a browser that it could not ask ChatGPT about.
const PAGE_NOT_ASKED: &str = "could not verify whether the current browser URL is allowed";

/// What the model is told of it besides, to pass on.
const PAGE_NEEDS_SIGN_IN: &str = "Web pages in a browser can only be seen and operated while this agent is signed in \
    with a ChatGPT account; an API key is not enough. Do not try another way to this page with Computer Use. Tell the \
    user that they can sign this agent in with ChatGPT in Janus, under Settings > Agents, and that other apps work \
    without it.";

/// What the server works with: the program, and what it is started with.
pub struct Setting {
    program: PathBuf,
    /// What goes before the program's own arguments: nothing, or the script a test's stand-in runs.
    first: Vec<String>,
    /// The agent's own folder, where the program keeps its files.
    home: PathBuf,
    codex: PathBuf,
    /// Where the program works, and the apps it opens with it.
    workdir: PathBuf,
    /// Whether the program is the one to run, asked before each start of it.
    verify: fn(&Path) -> Result<()>,
    /// Told why, when the program does not start.
    failed: Box<dyn Fn(&str) + Send>,
}

impl Setting {
    /// `program` for the agent whose folder is `home`. Without a folder of the agent's own nothing is started: the
    /// program would then write to the person's `~/.codex`.
    pub fn new(
        program: PathBuf,
        home: PathBuf,
        codex: PathBuf,
        workdir: PathBuf,
        failed: impl Fn(&str) + Send + 'static,
    ) -> Result<Setting> {
        if !home.is_absolute() || !home.is_dir() {
            bail!("Computer Use is not started without the agent's own CODEX_HOME: {:?} is no such folder", home);
        }
        if !codex.is_absolute() {
            bail!("Computer Use is not started without the full path of codex: {codex:?}");
        }
        let failed = Box::new(failed);
        Ok(Setting { program, first: vec![], home, codex, workdir, verify: super::pinned::verified, failed })
    }
}

/// Who waits for what the server says of a call, by the call's id.
#[derive(Clone, Default)]
struct Waiting(Arc<Mutex<HashMap<String, UnboundedSender<Value>>>>);

impl Waiting {
    /// Tell whoever waits for call `id`; false when nobody does any more.
    fn tell(&self, id: &Value, message: Value) -> bool {
        self.0.lock().unwrap().get(&id.to_string()).is_some_and(|to| to.send(message).is_ok())
    }

    fn is_waited_for(&self, id: &Value) -> bool {
        self.0.lock().unwrap().get(&id.to_string()).is_some_and(|to| !to.is_closed())
    }

    /// Nothing more comes of call `id`.
    fn done(&self, id: &Value) {
        self.0.lock().unwrap().remove(&id.to_string());
    }
}

/// The server of one session, at work until this is dropped; the program then ends.
pub struct Served {
    to: Sender<Value>,
    waiting: Waiting,
}

impl Served {
    pub fn start(setting: Setting) -> Served {
        let (to, heard) = channel();
        let waiting = Waiting::default();
        let mut relay = Relay::new(setting, waiting.clone(), heard);
        std::thread::spawn(move || {
            relay.run();
            if let Some(helper) = relay.helper.take() {
                helper.close();
            }
        });
        Served { to, waiting }
    }

    /// Take a message of the client's. For a request, what comes of it: the questions it raises, then its answer.
    pub fn take(&self, message: Value) -> Option<UnboundedReceiver<Value>> {
        let id = message["id"].clone();
        let said = (!id.is_null() && message["method"].is_string()).then(|| {
            let (to, said) = unbounded_channel();
            self.waiting.0.lock().unwrap().insert(id.to_string(), to);
            said
        });
        if self.to.send(message).is_err() {
            self.waiting.done(&id);
        }
        said
    }
}

/// A turn of a session, by Codex's ids.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Turn {
    session: String,
    turn: String,
}

impl Turn {
    /// The turn a call is of, as Codex says in its `_meta`.
    fn of(call: &Value) -> Option<Turn> {
        let about = &call["_meta"]["x-codex-turn-metadata"];
        let id = |key: &str| about[key].as_str().filter(|id| !id.trim().is_empty()).map(str::to_owned);
        Some(Turn { session: id("session_id")?, turn: id("turn_id")? })
    }

    /// Where the program notes that the person stopped it in this turn.
    fn stop_note(&self, home: &Path) -> PathBuf {
        let plain = |id: &str| -> String {
            id.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect()
        };
        home.join("cache/computer-use/interrupts").join(plain(&self.session)).join(plain(&self.turn))
    }
}

/// Whether the client says with `message` that it wants no more of call `id`.
fn withdraws(message: &Value, id: &Value) -> bool {
    message["method"] == "notifications/cancelled" && message["params"]["requestId"] == *id
}

/// Why a call came to nothing, when it is not to be answered: the client withdrew it, or the session ended.
enum Unanswered {
    Withdrawn,
    Gone,
}

struct Relay {
    setting: Setting,
    waiting: Waiting,
    heard: Receiver<Value>,
    /// What came while something else was done.
    later: VecDeque<Value>,
    /// How many questions were put to the client: the last one's id.
    asked: u64,
    helper: Option<Helper>,
    /// The turn of the call the program was last asked to do.
    last: Option<Turn>,
    /// The turn the person stopped, last.
    stopped: Option<Turn>,
    /// The apps the person allowed for the rest of a session, by session.
    allowed: HashMap<String, HashSet<String>>,
    /// Since when no call came, while the program is still at a turn.
    idle_since: Option<Instant>,
}

impl Relay {
    fn new(setting: Setting, waiting: Waiting, heard: Receiver<Value>) -> Relay {
        Relay {
            setting,
            waiting,
            heard,
            later: VecDeque::new(),
            asked: 0,
            helper: None,
            last: None,
            stopped: None,
            allowed: HashMap::new(),
            idle_since: None,
        }
    }

    fn run(&mut self) {
        while let Some(message) = self.later.pop_front().or_else(|| self.next()) {
            let (method, id) = (message["method"].as_str().unwrap_or_default(), &message["id"]);
            if id.is_null() || method.is_empty() {
                // A notice, or an answer nothing waits for any more.
                continue;
            }
            let answer = match method {
                "initialize" => Ok(tools::about(&message["params"]["protocolVersion"])),
                "ping" => Ok(json!({})),
                "tools/list" => Ok(json!({ "tools": tools::list() })),
                "tools/call" => match self.call(id, &message["params"]) {
                    Ok(result) => Ok(result),
                    Err(Unanswered::Withdrawn) => {
                        self.waiting.done(id);
                        continue;
                    }
                    Err(Unanswered::Gone) => return,
                },
                _ => Err(json!({ "code": -32601, "message": format!("no method {method}") })),
            };
            let (key, value) = match answer {
                Ok(result) => ("result", result),
                Err(error) => ("error", error),
            };
            // One nobody waits for any more is as good as told.
            self.waiting.tell(id, json!({ "jsonrpc": "2.0", "id": id, key: value }));
            self.waiting.done(id);
        }
    }

    /// Whether the client withdrew call `id`, in what it said until now, or waits for it no more.
    fn is_withdrawn(&mut self, id: &Value) -> bool {
        self.later.extend(self.heard.try_iter());
        !self.waiting.is_waited_for(id) || self.later.iter().any(|m| withdraws(m, id))
    }

    /// The next message; none when the client is gone. Meanwhile the program lets go of a turn no call comes of.
    fn next(&mut self) -> Option<Value> {
        if let Some(since) = self.idle_since {
            match self.heard.recv_timeout(LET_GO_AFTER.saturating_sub(since.elapsed())) {
                Ok(message) => return Some(message),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => {
                    self.idle_since = None;
                    self.leave_turn();
                }
            }
        }
        self.heard.recv().ok()
    }

    /// Answer `tools/call`; what goes wrong is told to the model.
    fn call(&mut self, id: &Value, params: &Value) -> Result<Value, Unanswered> {
        let told =
            |text: String, failed: bool| json!({ "content": [{ "type": "text", "text": text }], "isError": failed });
        let name = params["name"].as_str().unwrap_or_default();
        let Some(tool) = tools::named(name) else { return Ok(told(format!("there is no tool {name}"), true)) };
        let Some(turn) = Turn::of(params) else {
            return Ok(told(
                "Computer Use needs to know which turn a call is of, and this one does not say.".into(),
                true,
            ));
        };
        self.idle_since = None;
        let done = self.operate(id, tool, &params["arguments"], &turn);
        self.idle_since = self.helper.is_some().then(Instant::now);
        Ok(match done? {
            Ok(result) => json!({ "content": tools::shown(result), "isError": false }),
            Err(err) => {
                let mut text = format!("{err:#}");
                if text.contains(PAGE_NOT_ASKED) {
                    text = format!("{text}\n{PAGE_NEEDS_SIGN_IN}");
                }
                told(text, true)
            }
        })
    }

    /// Have the program do `tool` in `turn`, asking for each app it wants allowed.
    fn operate(
        &mut self,
        id: &Value,
        tool: &tools::Tool,
        arguments: &Value,
        turn: &Turn,
    ) -> Result<Result<Value>, Unanswered> {
        if self.is_stopped(turn) {
            return Ok(Err(anyhow::anyhow!(STOPPED)));
        }
        if self.helper.as_ref().is_some_and(|h| h.turn.as_ref().is_some_and(|t| t != turn)) {
            self.leave_turn();
        }
        // The apps allowed for this call, the one the program asked for last at the end.
        let mut allowed: Vec<String> = vec![];
        let mut new_starts = 0;
        loop {
            if self.is_withdrawn(id) {
                return Err(Unanswered::Withdrawn);
            }
            let answer = match self.ask_program(tool, arguments, turn, allowed.last().map(String::as_str)) {
                Ok(answer) => answer,
                Err(err) => return Ok(Err(err)),
            };
            match answer {
                Answer::Done(result) => return Ok(Ok(result)),
                Answer::Failed(why) if why.contains(NOT_READY) => {
                    self.helper = None;
                    if self.is_stopped(turn) {
                        return Ok(Err(anyhow::anyhow!(STOPPED)));
                    }
                    if new_starts == NEW_STARTS {
                        return Ok(Err(anyhow::anyhow!(why)));
                    }
                    new_starts += 1;
                }
                Answer::Failed(why) => return Ok(Err(anyhow::anyhow!(why))),
                Answer::Stopped => {
                    self.stopped = Some(turn.clone());
                    return Ok(Err(anyhow::anyhow!(STOPPED)));
                }
                Answer::Asks(app) => {
                    // Asked again for what was allowed: it would go round for ever.
                    if allowed.contains(&app.id) {
                        return Ok(Err(anyhow::anyhow!("Computer Use did not take the approval to use {}", app.name)));
                    }
                    if !self.allowed.get(&turn.session).is_some_and(|a| a.contains(&app.id))
                        && !self.approved(id, &app, turn)?
                    {
                        return Ok(Err(anyhow::anyhow!("Computer Use was not approved to use {}", app.name)));
                    }
                    allowed.push(app.id);
                    // Esc while the question was open.
                    if self.is_stopped(turn) {
                        return Ok(Err(anyhow::anyhow!(STOPPED)));
                    }
                }
            }
        }
    }

    /// Whether the person stopped the program in `turn`: seen here, or noted by the program, which may also have
    /// ended over it since the last call.
    fn is_stopped(&mut self, turn: &Turn) -> bool {
        if let Some(helper) = &mut self.helper
            && let Some(stopped) = helper.ended()
        {
            if stopped {
                // The turn it was let go of counts too: the person stopped what that turn does.
                self.stopped = self.last.clone();
            }
            self.helper = None;
        }
        self.stopped.as_ref() == Some(turn) || turn.stop_note(&self.setting.home).exists()
    }

    /// The program's answer; it is started first when it does not run. One that does not answer is ended: what it
    /// did is not known, and the next call starts another.
    fn ask_program(
        &mut self,
        tool: &tools::Tool,
        arguments: &Value,
        turn: &Turn,
        allowed: Option<&str>,
    ) -> Result<Answer> {
        if self.helper.is_none() {
            let started = (self.setting.verify)(&self.setting.program).and_then(|()| Helper::start(&self.setting));
            self.helper = Some(started.inspect_err(|err| (self.setting.failed)(&format!("{err:#}")))?);
        }
        let helper = self.helper.as_mut().context("the program does not run")?;
        helper.turn = Some(turn.clone());
        self.last = Some(turn.clone());
        let answer = helper.ask(tool.name, arguments, Some(turn), allowed, tool.within());
        if !matches!(answer, Ok(Answer::Done(_) | Answer::Failed(_) | Answer::Asks(_))) {
            self.helper = None;
        }
        answer
    }

    /// Tell the program that the turn it is at is over.
    fn leave_turn(&mut self) {
        let Some(helper) = &mut self.helper else { return };
        let Some(turn) = helper.turn.take() else { return };
        match helper.ask("end_turn", &json!({}), Some(&turn), None, helper::WITHIN) {
            Ok(Answer::Done(_)) => {}
            Ok(Answer::Stopped) => {
                self.stopped = Some(turn);
                self.helper = None;
            }
            Ok(Answer::Failed(_) | Answer::Asks(_)) | Err(_) => self.helper = None,
        }
    }

    /// Whether Codex lets the program use `app`, for call `id`: an MCP elicitation, marked as Codex marks the approval
    /// of a tool call, so that its permission mode answers it or the person is asked.
    fn approved(&mut self, id: &Value, app: &helper::App, turn: &Turn) -> Result<bool, Unanswered> {
        self.asked += 1;
        let question = format!("approval-{}", self.asked);
        let asked = self.waiting.tell(
            id,
            json!({
                "jsonrpc": "2.0", "id": question, "method": "elicitation/create",
                "params": {
                    "mode": "form",
                    "message": format!("Allow Codex to use {}?", app.name),
                    "requestedSchema": { "type": "object", "properties": {} },
                    "_meta": {
                        "codex_approval_kind": "mcp_tool_call",
                        "connector_id": "computer-use",
                        "connector_name": "Computer Use",
                        // Never for good: nothing of Janus's would say so afterwards, or take it back.
                        "persist": ["session"],
                        "riskLevel": app.risk,
                        "tool_params": { "app": app.id },
                        "tool_params_display": [{ "name": "app", "display_name": "App", "value": app.name }],
                    },
                },
            }),
        );
        if !asked {
            return Err(Unanswered::Withdrawn);
        }
        loop {
            let message = match self.heard.recv_timeout(STILL_WAITED_FOR) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) if self.waiting.is_waited_for(id) => continue,
                Err(RecvTimeoutError::Timeout) => return Err(Unanswered::Withdrawn),
                Err(RecvTimeoutError::Disconnected) => return Err(Unanswered::Gone),
            };
            if withdraws(&message, id) {
                return Err(Unanswered::Withdrawn);
            }
            if message["id"] != question.as_str() || message["method"].is_string() {
                self.later.push_back(message);
                continue;
            }
            let answer = &message["result"];
            let accepted = answer["action"] == "accept";
            if accepted && answer["_meta"]["persist"] == "session" {
                self.allowed.entry(turn.session.clone()).or_default().insert(app.id.clone());
            }
            return Ok(accepted);
        }
    }
}
