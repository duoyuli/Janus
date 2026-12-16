//! The steward's agent process: the pi SDK in a Node.js sidecar (`backend/src/steward/sidecar/`), compiled
//! into Janus and installed on demand into `cache/steward/<version>/` with `npm ci` from its own
//! lockfile, so every package is the one the lockfile names, with the hash it records, and no
//! install script runs. The version is the hash of its files; a new Janus with a different
//! sidecar installs it beside the old one.
//!
//! A wake of its own (a look over what came in, a collection, a merge) runs in a process of its
//! own: Janus writes `start` (model, key, system prompt, prompt and the tool definitions),
//! answers each tool call with what `tools` does, takes each summary the sidecar folded the
//! context into (`compacted`), and reads `done` or `error`. The conversation's agent is one
//! process that stays
//! (`conversation`), a run for each message, the messages written meanwhile put into it. A
//! process gets a built environment (no variables of Janus's own beyond the path and the
//! proxy), its own empty working directory, and is killed if a run goes quiet or round in circles.
//! Nothing limits how many tools a run calls or how long it works.

pub(crate) mod levels;

use crate::app::App;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const SCRIPT: &str = include_str!("sidecar.mjs");
/// How the context is kept within the model's window (`context.mjs`), imported by the script.
const CONTEXT: &str = include_str!("context.mjs");
const PACKAGE: &str = include_str!("package.json");
const LOCK: &str = include_str!("package-lock.json");
/// The marker of a finished install.
const MARKER: &str = ".janus-sidecar.json";
/// How long a run may go with no sign of work: no line from the sidecar (it writes `working` while
/// the model writes, `sidecar.mjs`), and no tool under way. A run that works goes on as long as it
/// needs.
const QUIET_LIMIT: Duration = Duration::from_secs(300);

/// The sidecar's version: the hash of its files, so a changed sidecar installs anew.
pub fn version() -> String {
    let mut h = Sha256::new();
    for part in [SCRIPT, CONTEXT, PACKAGE, LOCK] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    crate::base::util::hex(&h.finalize()[..6])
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

/// An install under way, as `install` says: what it ends with, or, should it end without
/// (a panic), that it was cut short, so it is never left installing.
struct Installing<'a> {
    app: &'a App,
    ended: bool,
}

impl<'a> Installing<'a> {
    fn begin(app: &'a App) -> Installing<'a> {
        *app.steward.install.lock().unwrap() = Install::Installing;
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
        *self.app.steward.install.lock().unwrap_or_else(|e| e.into_inner()) = to;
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

impl App {
    fn sidecar_dir(&self) -> PathBuf {
        self.cfg.layout.steward_sidecar().join(version())
    }

    /// Whether this Janus's sidecar is installed, being installed, or failed to.
    pub(crate) fn sidecar_install(&self) -> Install {
        let state = self.steward.install.lock().unwrap().clone();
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
        if let Install::Failed { error, at } = &*self.steward.install.lock().unwrap()
            && by == NeededBy::Background
            && at.elapsed() < RETRY_AFTER
        {
            bail!("管家的运行组件没装好：{error}");
        }
        // One install at a time: the others wait here, then find it in place. A panic while
        // installing leaves the lock as it was, not poisoned for good.
        let _one = self.steward.installer.lock().unwrap_or_else(|e| e.into_inner());
        if dir.join(MARKER).exists() {
            return Ok(dir);
        }
        let installing = Installing::begin(self);
        let result = self.install_sidecar(&dir);
        installing.end(&result);
        result.map(|()| dir)
    }

    fn install_sidecar(&self, dir: &Path) -> Result<()> {
        let parent = self.cfg.layout.steward_sidecar();
        std::fs::create_dir_all(&parent)?;
        let log = self.cfg.layout.steward_log();
        crate::agents::runtimes::check_node(&self.cfg.node, "管家")?;
        let staging = parent.join(format!(".staging-{}", crate::base::util::now_ms()));
        std::fs::create_dir_all(&staging)?;
        let result = (|| -> Result<()> {
            std::fs::write(staging.join("sidecar.mjs"), SCRIPT)?;
            std::fs::write(staging.join("context.mjs"), CONTEXT)?;
            std::fs::write(staging.join("package.json"), PACKAGE)?;
            std::fs::write(staging.join("package-lock.json"), LOCK)?;
            // The lockfile pins every package and its hash.
            crate::agents::runtimes::npm_install(&staging, crate::agents::runtimes::Npm::Lockfile, &log)?;
            std::fs::write(
                staging.join(MARKER),
                json!({ "version": version(), "installedAt": crate::base::util::now_ms() }).to_string(),
            )?;
            if dir.exists() {
                crate::base::layout::remove(dir);
            }
            std::fs::rename(&staging, dir)?;
            Ok(())
        })();
        if result.is_err() {
            crate::base::layout::remove(&staging);
        }
        result?;
        // Only this version is used from now on.
        for e in std::fs::read_dir(&parent)?.flatten() {
            if e.path() != dir {
                crate::base::layout::remove(&e.path());
            }
        }
        Ok(())
    }

    /// Start a sidecar process from install `dir`: a built environment (no variables of Janus's
    /// own beyond the path and the proxy), its own empty working directory, killed when dropped.
    pub(crate) fn spawn_sidecar(&self, dir: &Path) -> Result<Process> {
        let work = self.cfg.layout.steward_tmp();
        std::fs::create_dir_all(&work)?;
        let log = crate::base::util::open_log(&self.cfg.layout.steward_log())?;
        let mut cmd = tokio::process::Command::new(&self.cfg.node);
        cmd.arg(dir.join("sidecar.mjs"))
            .current_dir(&work)
            .env_clear()
            .env("HOME", &work)
            .env("TMPDIR", &work)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .kill_on_drop(true);
        // A proxy the person set for Janus is the way out for the model's requests too.
        for var in ["HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY", "https_proxy", "http_proxy", "no_proxy"] {
            if let Ok(v) = std::env::var(var) {
                cmd.env(var, v);
            }
        }
        let mut child = cmd.spawn().context("启动管家失败：找不到 Node")?;
        let stdin = child.stdin.take().context("管家没有输入")?;
        let lines = BufReader::new(child.stdout.take().context("管家没有输出")?).lines();
        Ok(Process { child, stdin, lines })
    }

    /// Run one wake of the agent in a process of its own: `start` goes in, each tool call is
    /// answered by `talk`, and the agent's last words come back, or what went wrong (a failed
    /// model call said against `settings`, `Settings::model_error`). `stop`, when notified, ends
    /// the process at once.
    // @project-doc docs/domains/20261202-steward.md#sidecar
    pub(crate) async fn run_sidecar(
        &self,
        dir: &Path,
        start: &Value,
        talk: &mut impl Talk,
        stop: Option<&tokio::sync::Notify>,
        settings: &crate::steward::Settings,
        l: crate::base::lang::Lang,
    ) -> Result<String> {
        let mut p = self.spawn_sidecar(dir)?;
        p.send(start).await?;
        let out = self.drive_sidecar(&mut p, talk, stop).await;
        let _ = p.child.start_kill();
        match out? {
            Ended::Done(text) => Ok(text),
            Ended::Failed(why) => Err(settings.model_error(&why, l).into()),
        }
    }

    /// Answer `p`'s lines through `talk` until its run ends (`done` or `error`), writing what
    /// `talk` has for it meanwhile (a message put into the run). An error when the process is
    /// gone, goes quiet (`QUIET_LIMIT`), goes round in circles (`Talk::stuck`), or `stop` is
    /// notified.
    pub(crate) async fn drive_sidecar(
        &self,
        p: &mut Process,
        talk: &mut impl Talk,
        stop: Option<&tokio::sync::Notify>,
    ) -> Result<Ended> {
        enum Next {
            Line(Option<String>),
            Out(Value),
        }
        let stopped = async {
            match stop {
                Some(n) => n.notified().await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(stopped);
        let mut deadline = tokio::time::Instant::now() + QUIET_LIMIT;
        loop {
            let next = tokio::select! {
                line = p.lines.next_line() => Next::Line(line?),
                out = talk.next() => Next::Out(out),
                () = tokio::time::sleep_until(deadline) => {
                    bail!("管家 {} 分钟没有动静（模型没有回应），已停止", QUIET_LIMIT.as_secs() / 60)
                }
                () = &mut stopped => bail!("已停止"),
            };
            let line = match next {
                Next::Out(v) => {
                    p.send(&v).await?;
                    continue;
                }
                Next::Line(None) => bail!("管家的进程意外退出了，详见 {}", self.cfg.layout.steward_log().display()),
                Next::Line(Some(line)) => line,
            };
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            match msg["type"].as_str() {
                Some("tool") => {
                    let name = msg["name"].as_str().unwrap_or_default();
                    let (text, error) = talk.tool(name, &msg["args"]).await;
                    if talk.stuck() {
                        bail!("管家反复用同样的参数调用同一个工具，结果一直没变，已停止");
                    }
                    p.send(&json!({ "type": "result", "id": msg["id"], "text": text, "error": error })).await?;
                }
                Some("compacted") => {
                    if let Some(summary) = msg["summary"].as_str().filter(|s| !s.trim().is_empty()) {
                        talk.compacted(summary, msg["through"].as_str());
                    }
                }
                Some("reply") => {
                    let id = talk.reply(msg["to"].as_str(), msg["text"].as_str().unwrap_or_default()).await;
                    p.send(&json!({ "type": "result", "id": msg["id"], "text": id, "error": false })).await?;
                }
                Some("steered") => {
                    talk.steered(msg["id"].as_str().unwrap_or_default(), msg["ok"].as_bool() == Some(true));
                }
                Some("done") => return Ok(Ended::Done(msg["text"].as_str().unwrap_or_default().to_string())),
                Some("error") => return Ok(Ended::Failed(msg["message"].as_str().unwrap_or("模型出错了").to_string())),
                _ => {}
            }
            // A sign of work: quiet is counted from here, after a tool however long it took.
            deadline = tokio::time::Instant::now() + QUIET_LIMIT;
        }
    }
}

/// A sidecar process: what goes in, and its lines coming out.
pub(crate) struct Process {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
}

impl Process {
    /// Write one line.
    pub(crate) async fn send(&mut self, line: &Value) -> Result<()> {
        self.stdin.write_all(format!("{line}\n").as_bytes()).await?;
        Ok(())
    }

    /// Whether it is still running.
    pub(crate) fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

/// How a run ended, the process still there: the agent's last words, or what the model said
/// went wrong.
pub(crate) enum Ended {
    Done(String),
    Failed(String),
}

/// Put a stand-in for the sidecar where this Janus's version would be installed: the script
/// `script` (run by the test's `node`, which is Python), for tests.
#[cfg(test)]
pub(crate) fn stand_in(layout: &crate::base::layout::Layout, script: &Path) {
    let dir = layout.steward_sidecar().join(version());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(script, dir.join("sidecar.mjs")).unwrap();
    std::fs::write(dir.join(MARKER), "{}").unwrap();
}

#[cfg(test)]
mod tests {
    use super::{Install, Installing, NeededBy};

    /// An install cut short (a panic) is not left installing; one that failed is not run again
    /// by the background for a while, but is when the person needs it.
    #[test]
    fn a_failed_install_is_tried_again_by_the_person_not_the_background() {
        let dir = crate::base::scratch::dir("steward-sidecar-install");
        let app = crate::app::test_app(&dir);
        drop(Installing::begin(&app));
        assert!(matches!(app.sidecar_install(), Install::Failed { ref error, .. } if error == "安装中断了"));
        // The test's `node` is no Node.js: the install fails.
        *app.steward.install.lock().unwrap() = Install::Missing;
        assert!(app.ensure_sidecar(NeededBy::Background).is_err());
        let Install::Failed { at: first, .. } = app.sidecar_install() else { panic!("not failed") };
        assert!(app.ensure_sidecar(NeededBy::Background).is_err());
        let Install::Failed { at: again, .. } = app.sidecar_install() else { panic!("not failed") };
        assert_eq!(again, first, "the background ran the failed install again");
        assert!(app.ensure_sidecar(NeededBy::Person).is_err());
        let Install::Failed { at: tried, .. } = app.sidecar_install() else { panic!("not failed") };
        assert!(tried > first, "the person's try did not run the install");
    }

    /// The context module's own tests (`backend/src/steward/sidecar/context.test.mjs`), with the Node.js on
    /// the path: they need no package.
    #[test]
    fn the_context_module_passes_its_tests() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/steward/sidecar");
        let out = std::process::Command::new("node")
            .args(["--test", "context.test.mjs"])
            .current_dir(&dir)
            .output()
            .expect("node runs the sidecar's tests: Node.js 22.19 or later on the path");
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
