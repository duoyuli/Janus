//! The assistant's agent process: the pi SDK in a Node.js sidecar (`backend/assistant/`), compiled
//! into Janus and installed on demand into `cache/assistant/<version>/` with `npm ci` from its own
//! lockfile, so every package is the one the lockfile names, with the hash it records, and no
//! install script runs. The version is the hash of the three files; a new Janus with a different
//! sidecar installs it beside the old one.
//!
//! One process runs per wake: Janus writes `start` (model, key, system prompt, history, prompt
//! and the tool definitions), answers each tool call with what `tools` does, and reads `done` or
//! `error`. The process gets a built environment (no variables of Janus's own beyond the path and
//! the proxy), its own empty working directory, and is killed if it outlives its time.
// @project-doc docs/domains/20261202-assistant.md#sidecar

use crate::orchestrator::App;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const SCRIPT: &str = include_str!("../../assistant/sidecar.mjs");
const PACKAGE: &str = include_str!("../../assistant/package.json");
const LOCK: &str = include_str!("../../assistant/package-lock.json");
/// The marker of a finished install.
const MARKER: &str = ".janus-sidecar.json";
/// How long one wake may take, all tool calls included.
const WAKE_LIMIT: Duration = Duration::from_secs(300);

/// The sidecar's version: the hash of its files, so a changed sidecar installs anew.
pub fn version() -> String {
    let mut h = Sha256::new();
    for part in [SCRIPT, PACKAGE, LOCK] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Where the sidecar's process is and how its install is going.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Install {
    #[default]
    Missing,
    Installing,
    Ready,
    Failed(String),
}

impl App {
    fn sidecar_dir(&self) -> PathBuf {
        self.cfg.layout.assistant_sidecar().join(version())
    }

    /// Whether this Janus's sidecar is installed, being installed, or failed to.
    pub(crate) fn sidecar_install(&self) -> Install {
        let state = self.assistant.install.lock().unwrap().clone();
        if state == Install::Installing {
            return state;
        }
        if self.sidecar_dir().join(MARKER).exists() {
            return Install::Ready;
        }
        state
    }

    /// Install the sidecar if it is not (blocking: `npm ci` downloads about 100 MB the first
    /// time). Older versions are removed once this one is in place.
    pub(crate) fn ensure_sidecar(&self) -> Result<PathBuf> {
        let dir = self.sidecar_dir();
        if dir.join(MARKER).exists() {
            return Ok(dir);
        }
        {
            let mut state = self.assistant.install.lock().unwrap();
            if *state == Install::Installing {
                bail!("助理的运行组件正在安装，稍后再试");
            }
            *state = Install::Installing;
        }
        self.assistant_changed();
        let result = self.install_sidecar(&dir);
        *self.assistant.install.lock().unwrap() = match &result {
            Ok(()) => Install::Ready,
            Err(e) => Install::Failed(format!("{e:#}")),
        };
        self.assistant_changed();
        result.map(|()| dir)
    }

    fn install_sidecar(&self, dir: &Path) -> Result<()> {
        let parent = self.cfg.layout.assistant_sidecar();
        std::fs::create_dir_all(&parent)?;
        let log = self.cfg.layout.assistant_log();
        std::fs::create_dir_all(log.parent().context("没有日志目录")?)?;
        crate::adapters::check_node(&self.cfg.node, "助理")?;
        let staging = parent.join(format!(".staging-{}", crate::util::now_ms()));
        std::fs::create_dir_all(&staging)?;
        let result = (|| -> Result<()> {
            std::fs::write(staging.join("sidecar.mjs"), SCRIPT)?;
            std::fs::write(staging.join("package.json"), PACKAGE)?;
            std::fs::write(staging.join("package-lock.json"), LOCK)?;
            // The lockfile pins every package and its hash; install scripts never run.
            crate::adapters::logged(
                std::process::Command::new("npm")
                    .args(["ci", "--omit=dev", "--ignore-scripts", "--no-audit", "--no-fund"])
                    .current_dir(&staging),
                &log,
            )?;
            std::fs::write(
                staging.join(MARKER),
                json!({ "version": version(), "installedAt": crate::util::now_ms() }).to_string(),
            )?;
            if dir.exists() {
                crate::layout::remove(dir);
            }
            std::fs::rename(&staging, dir)?;
            Ok(())
        })();
        if result.is_err() {
            crate::layout::remove(&staging);
        }
        result?;
        // Only this version is used from now on.
        for e in std::fs::read_dir(&parent)?.flatten() {
            if e.path() != dir {
                crate::layout::remove(&e.path());
            }
        }
        Ok(())
    }

    /// Run one wake of the agent: `start` goes in, each tool call is answered by `on_tool`, and
    /// the agent's last words come back, or what went wrong.
    pub(crate) async fn run_sidecar(
        &self,
        dir: &Path,
        start: &Value,
        mut on_tool: impl FnMut(&str, &Value) -> (String, bool),
    ) -> Result<String> {
        let work = self.cfg.layout.assistant_tmp();
        std::fs::create_dir_all(&work)?;
        let log = self.cfg.layout.assistant_log();
        std::fs::create_dir_all(log.parent().context("没有日志目录")?)?;
        let mut cmd = tokio::process::Command::new(&self.cfg.node);
        cmd.arg(dir.join("sidecar.mjs"))
            .current_dir(&work)
            .env_clear()
            .env("HOME", &work)
            .env("TMPDIR", &work)
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(std::fs::OpenOptions::new().create(true).append(true).open(&log)?))
            .kill_on_drop(true);
        // A proxy the person set for Janus is the way out for the model's requests too.
        for var in ["HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY", "https_proxy", "http_proxy", "no_proxy"] {
            if let Ok(v) = std::env::var(var) {
                cmd.env(var, v);
            }
        }
        let mut child = cmd.spawn().context("启动助理失败：找不到 Node")?;
        let mut stdin = child.stdin.take().context("助理没有输入")?;
        let mut lines = BufReader::new(child.stdout.take().context("助理没有输出")?).lines();
        stdin.write_all(format!("{start}\n").as_bytes()).await?;
        let talk = async {
            while let Some(line) = lines.next_line().await? {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
                match msg["type"].as_str() {
                    Some("tool") => {
                        let name = msg["name"].as_str().unwrap_or_default();
                        let (text, error) = on_tool(name, &msg["args"]);
                        let reply = json!({ "type": "result", "id": msg["id"], "text": text, "error": error });
                        stdin.write_all(format!("{reply}\n").as_bytes()).await?;
                    }
                    Some("done") => return Ok(msg["text"].as_str().unwrap_or_default().to_string()),
                    Some("error") => bail!("{}", msg["message"].as_str().unwrap_or("模型出错了")),
                    _ => {}
                }
            }
            bail!("助理的进程意外退出了，详见 {}", self.cfg.layout.assistant_log().display())
        };
        let out = match tokio::time::timeout(WAKE_LIMIT, talk).await {
            Ok(r) => r,
            Err(_) => Err(anyhow::anyhow!("助理 {} 秒还没做完，已停止", WAKE_LIMIT.as_secs())),
        };
        let _ = child.start_kill();
        out
    }
}

/// Put a stand-in for the sidecar where this Janus's version would be installed: the script
/// `script` (run by the test's `node`, which is Python), for tests.
#[cfg(test)]
pub(crate) fn stand_in(layout: &crate::layout::Layout, script: &Path) {
    let dir = layout.assistant_sidecar().join(version());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(script, dir.join("sidecar.mjs")).unwrap();
    std::fs::write(dir.join(MARKER), "{}").unwrap();
}
