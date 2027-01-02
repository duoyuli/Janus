//! The steward's agent process: the pi SDK in a Node.js sidecar (`janus_assets::sidecar`), compiled
//! into Janus and installed on demand into `cache/steward/<version>/` with `npm ci` from its own
//! lockfile, so every package is the one the lockfile names, with the hash it records, and no
//! install script runs. The version is the hash of its files; a new Janus with a different
//! sidecar installs it beside the old one.
//!
//! A wake of its own (a look over what came in, a collection, a merge) runs in a process of its
//! own: Janus writes `start` (model, key, system prompt, prompt and the tool definitions),
//! answers each tool call with what `tools` does, takes each summary the sidecar folded the
//! context into (`compacted`), and reads `done` or `error` (or `unreadable`, when the process
//! could not make out what Janus wrote). The conversation's agent is one process that stays
//! (`conversation`), a run for each message, the messages written meanwhile put into it. A
//! process gets a built environment (no variables of Janus's own beyond the path and the
//! proxy), its own empty working directory, and is killed if a run goes quiet or round in circles.
//! Nothing limits how many tools a run calls or how long it works.

pub(crate) mod levels;

use crate::Steward;
use crate::agent::model_error::ModelFailure;
use anyhow::{Context, Result, bail};
use janus_base::process::StartAsync;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use janus_kernel::assets::Sidecar;
/// The marker of a finished install.
pub(crate) const MARKER: &str = ".janus-sidecar.json";
/// How long a run may go with no sign of work: no line from the sidecar (it writes `working` while
/// the model writes, `sidecar.mjs`), and no tool under way. A run that works goes on as long as it
/// needs.
const QUIET_LIMIT: Duration = Duration::from_secs(300);

/// How long a run waits in all for the model's provider to answer again after errors that pass by
/// themselves (the sidecar's `patience`), and its first wait. For the background's own work, and for the
/// conversation, whose page says what it waits for.
pub(crate) const PATIENCE: Duration = Duration::from_secs(300);
const FIRST_WAIT: Duration = Duration::from_secs(1);
/// The same for a brief the person asked for: the apps end that request after 330 seconds, and it has to be
/// written, or to have failed for a reason they can read, by then.
pub(crate) const BRIEF_PATIENCE: Duration = Duration::from_secs(60);

/// A wait of `most` in all, as the lines to the sidecar say it.
pub(crate) fn patience(most: Duration) -> Value {
    json!({ "ms": most.as_millis() as u64, "firstMs": FIRST_WAIT.as_millis() as u64 })
}

/// The sidecar's version: the hash of its files, so a changed sidecar installs anew.
pub fn version(files: &Sidecar) -> String {
    let mut h = Sha256::new();
    for part in [files.script, files.context, files.package, files.lock] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    janus_base::util::hex(&h.finalize()[..6])
}

/// What a run's lines are answered with: each tool call, and in the conversation each answer and
/// each message put in.
pub(crate) trait Talk {
    /// The tool's text and whether it is an error.
    async fn tool(&mut self, name: &str, args: &Value) -> (String, bool);
    /// The sidecar folded the older context into `summary`, which reaches the conversation's
    /// message `through` (none when none of them went into it). Kept by the conversation only.
    fn compacted(&mut self, _summary: &str, _through: Option<&str>) {}
    /// The conversation's agent finished an answer to message `to`: kept, and the id it is
    /// kept under.
    async fn reply(&mut self, _to: Option<&str>, _text: &str) -> String {
        String::new()
    }
    /// Message `id` put into the run was taken in (`ok`), or came after it ended.
    fn steered(&mut self, _id: &str, _ok: bool) {}
    /// Whether the run goes round in circles and is to end (`agent::loops`).
    fn stuck(&self) -> bool {
        false
    }
    /// The run waits for the model's provider to be over `failure`, or goes on again (none).
    fn waits(&mut self, _failure: Option<&ModelFailure>) {}
    /// A line to write into the run while it goes: a message the person wrote meanwhile.
    async fn next(&mut self) -> Value {
        std::future::pending().await
    }
}

/// Where the sidecar's process is and how its install is going.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Install {
    #[default]
    Missing,
    Installing,
    Ready,
    /// What went wrong, and when: the background does not try again for `RETRY_AFTER`.
    Failed {
        error: String,
        at: std::time::Instant,
    },
}

/// How long after a failed install the background waits before it runs `npm ci` again; the
/// person, sending a message or trying the model, tries again at once.
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);

/// Who needs the sidecar: the person, waiting on it, or the background's own work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NeededBy {
    Person,
    Background,
}

impl NeededBy {
    /// How long a wake of its own waits for the model's provider. Not at all for the person: nothing shows
    /// them the wait, their request ends before it would, and they can try again themselves.
    pub(crate) fn patience(self) -> Option<Duration> {
        match self {
            NeededBy::Person => None,
            NeededBy::Background => Some(PATIENCE),
        }
    }
}

/// An install under way, as `install` says: what it ends with, or, should it end without
/// (a panic), that it was cut short, so it is never left installing.
struct Installing<'a> {
    app: &'a Steward,
    ended: bool,
}

impl<'a> Installing<'a> {
    fn begin(app: &'a Steward) -> Installing<'a> {
        *app.state.install.lock().unwrap() = Install::Installing;
        app.steward_changed();
        Installing { app, ended: false }
    }

    fn end(mut self, result: &Result<()>) {
        self.ended = true;
        self.set(match result {
            Ok(()) => Install::Ready,
            Err(e) => Install::Failed { error: format!("{e:#}"), at: std::time::Instant::now() },
        });
    }

    fn set(&self, to: Install) {
        *self.app.state.install.lock().unwrap_or_else(|e| e.into_inner()) = to;
        self.app.steward_changed();
    }
}

impl Drop for Installing<'_> {
    fn drop(&mut self) {
        if !self.ended {
            self.set(Install::Failed { error: "安装中断了".into(), at: std::time::Instant::now() });
        }
    }
}

impl Steward {
    fn sidecar_dir(&self) -> PathBuf {
        self.k.cfg.layout.steward_sidecar().join(version(&self.k.assets.sidecar))
    }

    /// Whether this Janus's sidecar is installed, being installed, or failed to.
    pub(crate) fn sidecar_install(&self) -> Install {
        let state = self.state.install.lock().unwrap().clone();
        if state == Install::Installing {
            return state;
        }
        if self.sidecar_dir().join(MARKER).exists() {
            return Install::Ready;
        }
        state
    }

    /// Install the sidecar if it is not (blocking: `npm ci` downloads about 100 MB the first
    /// time; an install under way is waited for and shared). Older versions are removed once
    /// this one is in place. For the background, an install that failed lately is not run again.
    pub(crate) fn ensure_sidecar(&self, by: NeededBy) -> Result<PathBuf> {
        let dir = self.sidecar_dir();
        if dir.join(MARKER).exists() {
            return Ok(dir);
        }
        if let Install::Failed { error, at } = &*self.state.install.lock().unwrap()
            && by == NeededBy::Background
            && at.elapsed() < RETRY_AFTER
        {
            bail!("管家的运行组件没装好：{error}");
        }
        // One install at a time: the others wait here, then find it in place. A panic while
        // installing leaves the lock as it was, not poisoned for good.
        let _one = self.state.installer.lock().unwrap_or_else(|e| e.into_inner());
        if dir.join(MARKER).exists() {
            return Ok(dir);
        }
        let installing = Installing::begin(self);
        let result = self.install_sidecar(&dir);
        installing.end(&result);
        result.map(|()| dir)
    }

    fn install_sidecar(&self, dir: &Path) -> Result<()> {
        let parent = self.k.cfg.layout.steward_sidecar();
        std::fs::create_dir_all(&parent)?;
        let log = self.k.cfg.layout.steward_log();
        janus_agents::runtimes::check_node(&self.k.cfg.node, "管家")?;
        let staging = parent.join(format!(".staging-{}", janus_base::util::now_ms()));
        std::fs::create_dir_all(&staging)?;
        let result = (|| -> Result<()> {
            let files = &self.k.assets.sidecar;
            std::fs::write(staging.join("sidecar.mjs"), files.script)?;
            std::fs::write(staging.join("context.mjs"), files.context)?;
            std::fs::write(staging.join("package.json"), files.package)?;
            std::fs::write(staging.join("package-lock.json"), files.lock)?;
            // The lockfile pins every package and its hash.
            janus_agents::runtimes::npm_install(
                &self.k.cfg.node,
                &staging,
                janus_agents::runtimes::Npm::Lockfile,
                &log,
            )?;
            std::fs::write(
                staging.join(MARKER),
                json!({ "version": version(&self.k.assets.sidecar), "installedAt": janus_base::util::now_ms() })
                    .to_string(),
            )?;
            if dir.exists() {
                janus_base::layout::remove(dir);
            }
            janus_base::sys::rename(&staging, dir)?;
            Ok(())
        })();
        if result.is_err() {
            janus_base::layout::remove(&staging);
        }
        result?;
        // Only this version is used from now on.
        for e in std::fs::read_dir(&parent)?.flatten() {
            if e.path() != dir {
                janus_base::layout::remove(&e.path());
            }
        }
        Ok(())
    }

    /// Start a sidecar process from install `dir`: a built environment (no variables of Janus's
    /// own beyond the path and the proxy), its own empty working directory, killed when dropped.
    pub(crate) fn spawn_sidecar(&self, dir: &Path) -> Result<Process> {
        let work = self.k.cfg.layout.steward_tmp();
        std::fs::create_dir_all(&work)?;
        let log = janus_base::util::open_log(&self.k.cfg.layout.steward_log())?;
        let mut cmd = tokio::process::Command::new(&self.k.cfg.node);
        cmd.arg(dir.join("sidecar.mjs"))
            .current_dir(&work)
            .env_clear()
            .envs(janus_base::sys::home_env(&work, &work))
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .kill_on_drop(true);
        // A proxy the person set for Janus is the way out for the model's requests too.
        let proxy = ["HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY", "https_proxy", "http_proxy", "no_proxy"];
        for var in proxy.iter().chain(janus_base::sys::PROGRAM_ENV) {
            if let Ok(v) = std::env::var(var) {
                cmd.env(var, v);
            }
        }
        let mut child = cmd.start().context("启动管家失败：找不到 Node")?;
        let stdin = child.stdin.take().context("管家没有输入")?;
        let lines = BufReader::new(child.stdout.take().context("管家没有输出")?).lines();
        Ok(Process { child, stdin, lines, deaf: false })
    }

    /// Run one wake of the agent in a process of its own: `start` goes in, each tool call is
    /// answered by `talk`, and the agent's last words come back, or what went wrong (a failed
    /// model call said against `settings`, `Settings::model_error`). Once `stop` is
    /// over the process ends at once.
    // @project-doc docs/domains/20261202-steward.md#sidecar
    pub(crate) async fn run_sidecar(
        &self,
        dir: &Path,
        start: &Value,
        talk: &mut impl Talk,
        stop: impl Future<Output = ()>,
        settings: &crate::Settings,
        l: janus_base::lang::Lang,
    ) -> Result<String> {
        let mut p = self.spawn_sidecar(dir)?;
        p.send(start).await;
        let out = self.drive_sidecar(&mut p, talk, stop).await;
        let _ = p.child.start_kill();
        match out? {
            Ended::Done(text) => Ok(text),
            Ended::Failed(why) => Err(settings.model_error(&why, l).into()),
        }
    }

    /// Answer `p`'s lines through `talk` until its run ends (`done` or `error`), writing what
    /// `talk` has for it meanwhile (a message put into the run). An error when the process is
    /// gone, could not make out a line, goes quiet (`QUIET_LIMIT`), goes round in circles
    /// (`Talk::stuck`), or `stop` is over.
    pub(crate) async fn drive_sidecar(
        &self,
        p: &mut Process,
        talk: &mut impl Talk,
        stop: impl Future<Output = ()>,
    ) -> Result<Ended> {
        enum Next {
            Line(Option<String>),
            Out(Value),
        }
        tokio::pin!(stop);
        let mut deadline = tokio::time::Instant::now() + QUIET_LIMIT;
        loop {
            let next = tokio::select! {
                line = p.lines.next_line() => Next::Line(line?),
                out = talk.next(), if !p.deaf => Next::Out(out),
                () = tokio::time::sleep_until(deadline) => {
                    bail!("管家 {} 分钟没有动静（模型没有回应），已停止", QUIET_LIMIT.as_secs() / 60)
                }
                () = &mut stop => bail!("已停止"),
            };
            let line = match next {
                Next::Out(v) => {
                    p.send(&v).await;
                    continue;
                }
                Next::Line(None) => bail!("管家的进程意外退出了，详见 {}", self.k.cfg.layout.steward_log().display()),
                Next::Line(Some(line)) => line,
            };
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            let mut wait = Duration::ZERO;
            match msg["type"].as_str() {
                // Nobody is left to take the answer: the call is not made.
                Some("tool") if p.deaf => {}
                Some("tool") => {
                    let name = msg["name"].as_str().unwrap_or_default();
                    let (text, error) = talk.tool(name, &msg["args"]).await;
                    if talk.stuck() {
                        bail!("管家反复用同样的参数调用同一个工具，结果一直没变，已停止");
                    }
                    p.send(&json!({ "type": "result", "id": msg["id"], "text": text, "error": error })).await;
                }
                Some("compacted") => {
                    if let Some(summary) = msg["summary"].as_str().filter(|s| !s.trim().is_empty()) {
                        talk.compacted(summary, msg["through"].as_str());
                    }
                }
                Some("reply") => {
                    let id = talk.reply(msg["to"].as_str(), msg["text"].as_str().unwrap_or_default()).await;
                    p.send(&json!({ "type": "result", "id": msg["id"], "text": id, "error": false })).await;
                }
                Some("steered") => {
                    talk.steered(msg["id"].as_str().unwrap_or_default(), msg["ok"].as_bool() == Some(true));
                }
                Some("done") => return Ok(Ended::Done(msg["text"].as_str().unwrap_or_default().to_string())),
                // Working again, after a wait if there was one.
                Some("working") => talk.waits(None),
                Some("waiting") => {
                    let failure: ModelFailure = serde_json::from_value(msg)?;
                    wait = Duration::from_millis(failure.ms.unwrap_or_default());
                    janus_base::config::log(format!(
                        "the steward's model failed ({} in a row), asked again in {:.1} s: {}",
                        failure.tries,
                        wait.as_secs_f64(),
                        failure.reason
                    ));
                    talk.waits(Some(&failure));
                }
                Some("error") => {
                    let failure: ModelFailure = serde_json::from_value(msg)?;
                    if !failure.reason.is_empty() {
                        janus_base::config::log(format!(
                            "the steward's model failed ({} in a row), not asked again: {}",
                            failure.tries, failure.reason
                        ));
                    }
                    return Ok(Ended::Failed(failure));
                }
                Some("unreadable") => {
                    bail!(
                        "管家的进程没读懂 Janus 发给它的内容，这一轮已停止，详见 {}",
                        self.k.cfg.layout.steward_log().display()
                    )
                }
                _ => {}
            }
            // A sign of work: quiet is counted from here, after a tool however long it took, and from
            // the end of a wait.
            deadline = tokio::time::Instant::now() + wait + QUIET_LIMIT;
        }
    }
}

/// A sidecar process: what goes in, and its lines coming out.
pub(crate) struct Process {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    /// It takes nothing more: a write to it failed.
    deaf: bool,
}

impl Process {
    /// Write one line. A process that takes it no more is gone, or going: that is logged and not
    /// an error here, since what it said last, or its end, still waits among its lines and says
    /// what happened. The broken pipe would only read as trouble with the network.
    pub(crate) async fn send(&mut self, line: &Value) {
        if self.deaf {
            return;
        }
        if let Err(e) = self.stdin.write_all(format!("{line}\n").as_bytes()).await {
            janus_base::config::log(format!("the steward's process takes nothing more: {e}"));
            self.deaf = true;
        }
    }

    /// Whether it is still running.
    pub(crate) fn alive(&mut self) -> bool {
        !self.deaf && matches!(self.child.try_wait(), Ok(None))
    }
}

/// How a run ended, the process still there: the agent's last words, or what the model said
/// went wrong.
pub(crate) enum Ended {
    Done(String),
    Failed(ModelFailure),
}

#[cfg(test)]
mod tests {
    use super::{Install, Installing, NeededBy};

    /// An install cut short (a panic) is not left installing; one that failed is not run again
    /// by the background for a while, but is when the person needs it.
    #[test]
    fn a_failed_install_is_tried_again_by_the_person_not_the_background() {
        let dir = janus_base::testkit::scratch::dir("steward-sidecar-install");
        let app = crate::testkit::steward(&dir);
        drop(Installing::begin(&app));
        assert!(matches!(app.sidecar_install(), Install::Failed { ref error, .. } if error == "安装中断了"));
        // The test's `node` is no Node.js: the install fails.
        *app.state.install.lock().unwrap() = Install::Missing;
        assert!(app.ensure_sidecar(NeededBy::Background).is_err());
        let Install::Failed { at: first, .. } = app.sidecar_install() else { panic!("not failed") };
        assert!(app.ensure_sidecar(NeededBy::Background).is_err());
        let Install::Failed { at: again, .. } = app.sidecar_install() else { panic!("not failed") };
        assert_eq!(again, first, "the background ran the failed install again");
        assert!(app.ensure_sidecar(NeededBy::Person).is_err());
        let Install::Failed { at: tried, .. } = app.sidecar_install() else { panic!("not failed") };
        assert!(tried > first, "the person's try did not run the install");
    }
}
