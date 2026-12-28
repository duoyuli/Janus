//! OpenAI's program while it runs: a request a line on its input, an answer a line on its output, the way
//! their own client talks to it. It ends when Janus's server does, which it is told the process of.

use super::{Setting, Turn};
use anyhow::{Context, Result, bail};
use janus_base::process::Start;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the program has for a request.
pub const WITHIN: Duration = Duration::from_secs(10);

/// What it ends with when the person pressed Esc.
const STOPPED: i32 = 130;

/// How long it has to end once asked to, or once its output closed.
const TO_END: Duration = Duration::from_secs(3);

/// The most of its error output that is kept, from the end.
const ERRORS_KEPT: usize = 2000;

/// An app the program wants allowed.
#[derive(Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub risk: String,
}

/// What came of a request.
#[derive(Debug, PartialEq)]
pub enum Answer {
    Done(Value),
    Failed(String),
    Asks(App),
    /// The person pressed Esc, and the program ended.
    Stopped,
}

pub struct Helper {
    child: Child,
    input: ChildStdin,
    answers: Receiver<String>,
    errors: Arc<Mutex<String>>,
    asked: u64,
    /// The turn it was last asked something in, and is still at.
    pub turn: Option<Turn>,
}

impl Helper {
    pub fn start(of: &Setting) -> Result<Helper> {
        let mut child = Command::new(&of.program)
            .args(&of.first)
            .args(["--parent-pid", &std::process::id().to_string()])
            .env("CODEX_HOME", &of.home)
            .env(super::CODEX, &of.codex)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // What it opens is the person's: Janus's own environment, which is theirs, and no folder a session
            // works in.
            .current_dir(&of.workdir)
            .start()
            .context("Computer Use could not be started")?;
        let input = child.stdin.take().context("no input")?;
        let (output, errors) = (child.stdout.take().context("no output")?, child.stderr.take().context("no errors")?);
        let (said, answers) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if said.send(line).is_err() {
                    break;
                }
            }
        });
        let kept = Arc::new(Mutex::new(String::new()));
        let keep = kept.clone();
        std::thread::spawn(move || keep_end(errors, &keep));
        Ok(Helper { child, input, answers, errors: kept, asked: 0, turn: None })
    }

    /// Ask for `method`; `allowed` is the app the person let it use. An error when there is no telling what came of
    /// it: the program ended or did not answer in time, and is not to be asked again.
    pub fn ask(
        &mut self,
        method: &str,
        params: &Value,
        turn: Option<&Turn>,
        allowed: Option<&str>,
        within: Duration,
    ) -> Result<Answer> {
        self.asked += 1;
        let mut about = json!({ "x-oai-cua-request-budget-ms": within.as_millis() as u64 });
        if let Some(turn) = turn {
            about["session_id"] = json!(turn.session);
            about["turn_id"] = json!(turn.turn);
        }
        if let Some(app) = allowed {
            about["x-oai-cua-approved-app"] = json!(app);
        }
        let params = if params.is_object() { params } else { &json!({}) };
        let request = json!({ "id": self.asked, "method": method, "params": params, "meta": about });
        if writeln!(self.input, "{request}").and_then(|()| self.input.flush()).is_err() {
            return self.ending();
        }
        let until = Instant::now() + within;
        loop {
            let line = match self.answers.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => line,
                Err(RecvTimeoutError::Disconnected) => return self.ending(),
                Err(RecvTimeoutError::Timeout) => {
                    bail!("Computer Use did not answer in {} seconds; look at the window again", within.as_secs())
                }
            };
            let Ok(answer) = serde_json::from_str::<Value>(&line) else { continue };
            // What it says unasked, or answers to a request given up, has another number.
            if answer["id"] == self.asked {
                return Ok(read(&answer));
            }
        }
    }

    /// Whether it ended, and then whether over the person's Esc.
    pub fn ended(&mut self) -> Option<bool> {
        self.child.try_wait().ok().flatten().map(|status| status.code() == Some(STOPPED))
    }

    /// Its output closed: how it ended.
    fn ending(&mut self) -> Result<Answer> {
        let status = self.wait().context("Computer Use closed its output and did not end")?;
        if status.code() == Some(STOPPED) {
            return Ok(Answer::Stopped);
        }
        let errors = self.errors.lock().unwrap().trim().to_string();
        bail!("Computer Use ended ({status}) {errors}")
    }

    fn wait(&mut self) -> Option<std::process::ExitStatus> {
        let until = Instant::now() + TO_END;
        while Instant::now() < until {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// Ask it to end; dropped, it is ended either way.
    pub fn close(mut self) {
        let turn = self.turn.take();
        // It may end before it answers, which is as good.
        let _ = self.ask("close", &json!({}), turn.as_ref(), None, TO_END);
        self.wait();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // One that ended already is what is asked for.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Keep the end of what `from` says in `kept`, and go on reading, so that it never waits for a reader.
fn keep_end(mut from: impl Read, kept: &Mutex<String>) {
    let mut part = [0u8; 4096];
    while let Ok(n) = from.read(&mut part) {
        if n == 0 {
            break;
        }
        let mut kept = kept.lock().unwrap();
        kept.push_str(&String::from_utf8_lossy(&part[..n]));
        let over = kept.len().saturating_sub(ERRORS_KEPT);
        let over = (over..=kept.len()).find(|i| kept.is_char_boundary(*i)).unwrap_or(0);
        kept.drain(..over);
    }
}

fn read(answer: &Value) -> Answer {
    if answer["ok"] == true {
        return Answer::Done(answer["result"].clone());
    }
    let asks = &answer["approvalRequest"];
    if let Some(id) = asks["app"].as_str() {
        let text = |key: &str, else_: &str| asks[key].as_str().filter(|t| !t.is_empty()).unwrap_or(else_).to_string();
        return Answer::Asks(App { id: id.into(), name: text("displayName", id), risk: text("riskLevel", "low") });
    }
    let error = &answer["error"];
    let why = error.as_str().or_else(|| error["message"].as_str()).map(str::to_owned);
    Answer::Failed(why.unwrap_or_else(|| format!("Computer Use answered {answer}")))
}
