//! Letting an agent operate this computer: OpenAI's own program for it, which only comes inside the
//! ChatGPT desktop app. Janus takes it from OpenAI's update feed (`feed`), keeps it only once the system
//! confirms whose it is, and puts a copy in the configuration directory of every agent of a kind that can
//! use it (`Profile::computer_use`). A session gets it as a command MCP server when it opens. Janus writes
//! nothing in any agent's configuration; the program itself adds a `notify` line to the agent's
//! `config.toml`, which its sessions do not depend on.
//!
//! On macOS the program is an MCP server, Codex Computer Use, and finds itself through `CODEX_HOME`, so an
//! agent's copy must be where it is. On Windows it is a program of one file, always the version `pinned`
//! names, and the MCP server is Janus's own (`relay`).
//!
//! All of it happens in the background. A session never waits for it: without a copy it opens
//! without the tools (docs/decisions/20261223-agent_runtimes.md#computer_use).

pub mod feed;
mod pinned;
pub mod relay;
pub mod view;
mod zip;

use crate::kinds::AgentKind;
use crate::runtimes::jobs::Failure;
use crate::runtimes::{VersionPin, logged, newer, note, packed::signed_by, prune, run_text, switch_current};
use crate::{Agent, Agents};
use anyhow::{Context, Result, bail};
use janus_base::sys::{Os, RealPath};
use janus_base::util::now_ms;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The folder the program is in: on macOS the app, as OpenAI names it.
pub const APP: &str = match Os::HERE {
    Os::Macos => "Codex Computer Use.app",
    Os::Windows => "Codex Computer Use",
};

/// Its part that a session starts: the MCP server, or on Windows what `relay` starts.
pub(crate) const CLIENT: &str = match Os::HERE {
    Os::Macos => "Contents/SharedSupport/SkyComputerUseClient.app/Contents/MacOS/SkyComputerUseClient",
    Os::Windows => pinned::HERE.name,
};

/// Its file that is another one in every build: what carries the build's number, or the one file it is.
const BUILD: &str = match Os::HERE {
    Os::Macos => "Contents/Info.plist",
    Os::Windows => CLIENT,
};

/// Beside an agent's copy: a newer one, checked, that waits until nothing uses the copy.
const NEXT: &str = ".next";

/// The name of its MCP server in a session.
pub const SERVER: &str = "computer-use";

/// What its log goes by among the runtimes' (`Layout::runtime_log`).
pub const LOG: &str = "computer-use";

/// OpenAI's Apple team (the Developer ID's team identifier).
const TEAM: &str = "2DC432GLL2";

/// After a try that failed, a session that finds no copy asks for another only once this long has
/// passed; the regular check and the person's own retry do not wait.
const TRY_AGAIN_AFTER: i64 = 60 * 60 * 1000;

/// How long Janus looks out for a deleted agent's copy to stop, and how often; one still running
/// then goes at the next check.
const LEFT_CHECKS: (u32, Duration) = (60, Duration::from_secs(10));

/// Where the program comes from and how it is checked, as the composition root gives it.
pub struct Source {
    /// The folder of OpenAI's update feeds (`feed::OFFICIAL`); empty in tests that take nothing.
    pub base: String,
    /// The one release to take, when the feed is not asked for the newest.
    only: Option<&'static pinned::Pinned>,
    /// Whether an unpacked copy is the program (`verified`); its output goes to the log.
    pub verify: fn(&Path, &Path) -> Result<()>,
}

/// How a session is given the program.
pub enum Given {
    /// Its own MCP server, in ACP's shape, which Codex starts.
    Program(Value),
    /// Through Janus's server of it (`Agents::serve_computer_use`).
    Served,
}

impl Source {
    /// Nothing to get, and any copy there is will do: in tests.
    pub fn none() -> Source {
        Source { base: String::new(), only: None, verify: verified }
    }

    /// What OpenAI publishes under `base`, and what comes from there checked with the system.
    pub fn at(base: String) -> Source {
        match Os::HERE {
            Os::Macos => Source { base, only: None, verify: verified },
            Os::Windows => {
                Source { base, only: Some(&pinned::HERE), verify: |app, _| pinned::verified(&app.join(CLIENT)) }
            }
        }
    }
}

/// How getting the program went last.
#[derive(Clone, Debug, Default)]
enum Preparing {
    #[default]
    NotYet,
    Running,
    Ended {
        at: i64,
        failure: Option<Failure>,
    },
}

/// What a session showed of the program, from its calls (`Agents::computer_use_seen`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// It answered.
    Works,
    /// It did not start: Codex's words for why.
    NotStarted(String),
    /// macOS has not let it look at the screen or operate apps.
    NotPermitted,
}

/// What this Janus knows of the program besides what is on disk. A restart forgets it: the next
/// check or session finds out again.
#[derive(Default)]
pub struct State {
    preparing: Mutex<Preparing>,
    /// One copy put in place at a time.
    placing: Mutex<()>,
    /// The agents whose last session could not start it, and why.
    not_started: Mutex<HashMap<String, String>>,
    /// macOS turned it down the last time it was used. One answer for the Mac: every copy carries
    /// the same signature, which is what macOS asks about.
    not_permitted: Mutex<bool>,
}

/// How one agent stands with the program, for its line on the settings page (`view`).
#[derive(Clone, Debug, Default)]
pub struct Standing {
    /// Its copy is in place: its sessions have the tools.
    pub ready: bool,
    pub preparing: bool,
    pub(crate) failure: Option<Failure>,
    pub not_started: Option<String>,
    pub not_permitted: bool,
    /// Pages in a browser are kept from it: it asks ChatGPT about each first, and the agent is not signed in
    /// there.
    pub no_web: bool,
}

impl Agents {
    /// The agents that get the program: every one of a kind that can use it.
    fn computer_users(&self) -> Result<Vec<Agent>> {
        let all = self.k.db.list::<Agent>()?;
        Ok(all
            .into_iter()
            .filter(|a| self.k.cfg.features.computer_use && a.kind.profile().computer_use.is_some())
            .collect())
    }

    /// The agent's folder for its copy, where the program looks for itself.
    fn computer_use_home(&self, id: &str) -> PathBuf {
        self.agent_config(id).join("computer-use")
    }

    /// The version of the program sessions could get now, unpacked and checked.
    fn computer_use_current(&self) -> Option<PathBuf> {
        self.k.cfg.layout.computer_use().join("current").real_path().ok().filter(|dir| dir.join(APP).is_dir())
    }

    /// Whether the copy `app` has the program, and the one version sessions may start where that is written in the
    /// code: a copy from before an update of Janus, or a damaged one, is none.
    fn is_whole(&self, app: &Path) -> bool {
        let client = app.join(CLIENT);
        match self.cfg.computer_use.only {
            Some(only) => std::fs::read(client).is_ok_and(|content| only.is(&content)),
            None => client.is_file(),
        }
    }

    fn computer_use_log(&self) -> PathBuf {
        self.k.cfg.layout.runtime_log(LOG)
    }

    /// How agent `c` stands with the program; `None` for a kind that cannot use it.
    pub(crate) fn computer_use_standing(&self, c: &Agent) -> Option<Standing> {
        if !self.k.cfg.features.computer_use || c.kind.profile().computer_use.is_none() {
            return None;
        }
        let preparing = self.computer_use.preparing.lock().unwrap().clone();
        Some(Standing {
            ready: self.is_whole(&self.computer_use_home(&c.id).join(APP)),
            preparing: !matches!(preparing, Preparing::Ended { .. }),
            failure: match preparing {
                Preparing::Ended { failure, .. } => failure,
                _ => None,
            },
            not_started: self.computer_use.not_started.lock().unwrap().get(&c.id).cloned(),
            not_permitted: *self.computer_use.not_permitted.lock().unwrap(),
            no_web: Os::HERE == Os::Windows
                && (c.auth == crate::AuthMethod::Apikey
                    || !crate::kinds::codex::signed_in_to_chatgpt(&self.agent_config(&c.id))),
        })
    }

    /// Get the program and put it in every agent's place, in the background: when an agent is
    /// saved, at the regular check, when the person asks again, or when a session finds no copy.
    /// Nothing when it is being done already.
    pub fn prepare_computer_use(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || app.check_computer_use());
    }

    /// `prepare_computer_use`, blocking.
    // @project-doc docs/architecture/20261031-runtimes.md#computer_use
    pub fn check_computer_use(&self) {
        let done = (|| -> Result<()> {
            if !self.clear_left_computer_use()? {
                janus_base::config::log("a deleted agent's Codex Computer Use still runs; it goes once it stopped");
            }
            let agents = self.computer_users()?;
            if agents.is_empty() || self.cfg.computer_use.base.is_empty() {
                return Ok(());
            }
            let Some(mut job) = PrepareGuard::begin(self, &agents) else { return Ok(()) };
            let got = self.get_computer_use(&mut job.ids);
            job.finish(got);
            Ok(())
        })();
        janus_base::config::logged(done, "getting Codex Computer Use");
    }

    /// The version to have, downloaded unless it is here, in the place of every agent, those saved
    /// meanwhile too, which join `ids`. A copy already here is put in place even when there is no
    /// newer one to be had.
    fn get_computer_use(&self, ids: &mut Vec<String>) -> Result<()> {
        let log = self.computer_use_log();
        std::fs::create_dir_all(log.parent().context("no log folder")?)?;
        let got = self.install_computer_use(&log);
        if let Err(err) = &got {
            note(&log, &format!("没有准备好：{err:#}"));
        }
        let (mut placed, mut seen) = (Ok(()), HashSet::new());
        while let Some(a) = self.computer_users()?.into_iter().find(|a| !seen.contains(&a.id)) {
            if let Err(err) = self.place_computer_use(&a.id) {
                note(&log, &format!("没能放进 {}：{err:#}", a.name));
                placed = Err(err);
            }
            if !ids.contains(&a.id) {
                ids.push(a.id.clone());
            }
            seen.insert(a.id);
        }
        got.and(placed)
    }

    /// Download the newest version when it is newer than the one here, or the one there is to take when it
    /// is another: into a staging folder, checked there, and only then under its version.
    fn install_computer_use(&self, log: &Path) -> Result<()> {
        let dir = self.k.cfg.layout.computer_use();
        let source = &self.cfg.computer_use;
        let newest = match source.only {
            Some(only) => feed::pinned(&source.base, only),
            None => feed::newest(&source.base)?,
        };
        let here = self.computer_use_current().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
        let enough = |here: &str| match source.only {
            Some(only) => here == only.version && self.is_whole(&dir.join(here).join(APP)),
            None => !newer(&newest.version, here),
        };
        if here.as_deref().is_some_and(enough) {
            return Ok(());
        }
        note(log, &format!("开始下载 {}", newest.version));
        std::fs::create_dir_all(&dir)?;
        let staging = tempfile::Builder::new().prefix(".staging-").tempdir_in(&dir)?;
        feed::fetch(&newest, staging.path(), log)?;
        (self.cfg.computer_use.verify)(&staging.path().join(APP), log)?;
        let about = json!({ "id": SERVER, "version": newest.version, "installedAt": now_ms() });
        std::fs::write(staging.path().join(".janus-runtime.json"), serde_json::to_vec_pretty(&about)?)?;
        let target = dir.join(&newest.version);
        if target.exists() {
            std::fs::remove_dir_all(&target)?;
        }
        janus_base::sys::once_free(|| std::fs::rename(staging.path(), &target))?;
        switch_current(&dir, &newest.version)?;
        prune(&dir, &newest.version, None, &self.runtime_state);
        note(log, &format!("已下载并核对 {}", newest.version));
        Ok(())
    }

    /// Put the current version in the place of agent `id`: cloned beside it and checked again
    /// (`NEXT`), then swapped in at once, so the agent has a whole copy or none. One it already has
    /// stays while anything still runs from it or a session holds it; the next session swaps it.
    fn place_computer_use(&self, id: &str) -> Result<()> {
        let Some(current) = self.computer_use_current() else { return Ok(()) };
        let _one = self.computer_use.placing.lock().unwrap();
        let (from, home) = (current.join(APP), self.computer_use_home(id));
        let to = home.join(APP);
        let next = home.join(NEXT);
        if same_build(&from, &to) {
            janus_base::layout::remove(&next);
            return Ok(());
        }
        std::fs::create_dir_all(&home)?;
        // What a Janus that stopped halfway left.
        for e in std::fs::read_dir(&home)?.flatten() {
            if e.file_name().to_string_lossy().starts_with(".staging-") {
                janus_base::layout::remove(&e.path());
            }
        }
        if !same_build(&from, &next.join(APP)) {
            let log = self.computer_use_log();
            let staging = tempfile::Builder::new().prefix(".staging-").tempdir_in(&home)?;
            let copy = staging.path().join(APP);
            janus_base::sys::copy_program(&from, &copy).context("没能复制一份")?;
            (self.cfg.computer_use.verify)(&copy, &log)?;
            janus_base::layout::remove(&next);
            janus_base::sys::once_free(|| std::fs::rename(staging.path(), &next))?;
        }
        self.swap_in_computer_use(&home)
    }

    /// Put the checked copy that waits in `home` in place, unless the one there is in use.
    fn swap_in_computer_use(&self, home: &Path) -> Result<()> {
        let (next, to) = (home.join(NEXT), home.join(APP));
        let copy = next.join(APP);
        if !copy.is_dir() || (to.exists() && runs_from(home)) {
            return Ok(());
        }
        let mut swapped = false;
        self.runtime_state.unless_pinned(home, || {
            swapped = true;
            if to.exists() {
                janus_base::sys::swap(&copy, &to).context("没能换上新的一份")
            } else {
                Ok(janus_base::sys::once_free(|| std::fs::rename(&copy, &to))?)
            }
        })?;
        if swapped {
            janus_base::layout::remove(&next);
        }
        Ok(())
    }

    /// Hold agent `id`'s copy for a session about to open: the newer one that waits, if one does,
    /// swapped in first when nothing uses it, then left as it is while the session lives. None
    /// without one; it is then asked for, for the next session. The session does not wait for a copy
    /// to be made or checked.
    pub fn hold_computer_use(self: &Arc<Self>, id: &str, kind: AgentKind) -> Option<Arc<VersionPin>> {
        if !self.k.cfg.features.computer_use || kind.profile().computer_use.is_none() {
            return None;
        }
        let home = self.computer_use_home(id);
        if let Ok(_one) = self.computer_use.placing.try_lock() {
            janus_base::config::logged(self.swap_in_computer_use(&home), "putting Codex Computer Use in place");
        }
        if !self.is_whole(&home.join(APP)) {
            let lately = match &*self.computer_use.preparing.lock().unwrap() {
                Preparing::Ended { failure: Some(_), at } => now_ms() - at < TRY_AGAIN_AFTER,
                Preparing::Ended { failure: None, .. } | Preparing::NotYet | Preparing::Running => false,
            };
            if !lately {
                self.prepare_computer_use();
            }
            return None;
        }
        Some(self.runtime_state.pin(home.real_path().ok()?))
    }

    /// How a session of agent `id` is given the program; `None` while the agent has no copy. Two things it cannot do
    /// without: `CODEX_HOME`, where it keeps its files and, on macOS, finds its own background part (without it,
    /// that is the person's `~/.codex`), and a `codex`, which it asks for the person's policies: the one the runtime
    /// brings.
    ///
    /// On macOS the program calls being started this way its old one, and OpenAI's newer plugin goes another
    /// way: when it stops starting, look there first.
    pub fn computer_use_given(&self, id: &str, kind: AgentKind) -> Option<Given> {
        let (client, bin) = self.computer_use_parts(id, kind)?;
        let home = json!({ "name": "CODEX_HOME", "value": self.agent_config(id) });
        Some(match Os::HERE {
            Os::Macos => Given::Program(json!({
                "name": SERVER, "command": client, "args": ["mcp"],
                "env": [home, { "name": "PATH", "value": format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bin.display()) }],
            })),
            Os::Windows => Given::Served,
        })
    }

    /// Agent `id`'s copy of the program and the folder with the runtime's `codex`; `None` without either.
    fn computer_use_parts(&self, id: &str, kind: AgentKind) -> Option<(PathBuf, PathBuf)> {
        let cli = kind.profile().computer_use.filter(|_| self.k.cfg.features.computer_use)?;
        let app = self.computer_use_home(id).join(APP);
        if !self.is_whole(&app) {
            return None;
        }
        let Some(bin) = self.runtime_ready(kind).and_then(|version| cli(&version)) else {
            janus_base::config::log(format!("{kind}'s runtime has no command of its own: no computer use"));
            return None;
        };
        Some((app.join(CLIENT), bin))
    }

    /// Start the server a session of agent `id` operates this computer through (`Given::Served`).
    pub fn serve_computer_use(self: &Arc<Self>, id: &str, kind: AgentKind) -> Result<relay::Served> {
        let (client, bin) = self.computer_use_parts(id, kind).context("this agent has no Computer Use")?;
        let (agents, of) = (self.clone(), id.to_string());
        let setting = relay::Setting::new(
            client,
            self.agent_config(id),
            bin.join(janus_base::sys::program("codex")),
            self.k.cfg.host_home.clone(),
            move |why| agents.computer_use_seen(&of, Seen::NotStarted(why.to_string())),
        )?;
        Ok(relay::Served::start(setting))
    }

    /// A session of agent `id` showed how the program stands; the settings page says so.
    pub fn computer_use_seen(&self, id: &str, seen: Seen) {
        let s = &self.computer_use;
        let mut changed = {
            let mut not_started = s.not_started.lock().unwrap();
            match &seen {
                Seen::NotStarted(why) => not_started.insert(id.to_string(), why.clone()).as_ref() != Some(why),
                Seen::Works | Seen::NotPermitted => not_started.remove(id).is_some(),
            }
        };
        if !matches!(seen, Seen::NotStarted(_)) {
            let refused = seen == Seen::NotPermitted;
            changed |= std::mem::replace(&mut *s.not_permitted.lock().unwrap(), refused) != refused;
        }
        if changed {
            self.tell_agents([id]);
        }
    }

    /// The app reads these agents again.
    fn tell_agents<'a>(&self, ids: impl IntoIterator<Item = &'a str>) {
        for id in ids {
            let _ = self.k.changes.send(janus_kernel::Change::Agents(id.to_string()));
        }
    }

    /// Whether agent `id`'s copy still runs, so deleting the agent leaves it for now
    /// (`clear_left_computer_use`).
    pub(crate) fn computer_use_runs(&self, id: &str) -> bool {
        let home = self.computer_use_home(id);
        home.is_dir() && runs_from(&home)
    }

    /// Clear away all of a deleted agent's folder but its copy of the program, which still runs,
    /// and the copy once it stopped.
    pub(crate) fn leave_computer_use(self: &Arc<Self>, id: &str) {
        let (dir, config) = (self.agent_dir(id), self.agent_config(id));
        for (folder, keep) in [(&dir, &config), (&config, &self.computer_use_home(id))] {
            for e in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| e.path() != *keep) {
                janus_base::layout::remove(&e.path());
            }
        }
        let app = self.clone();
        std::thread::spawn(move || {
            let (times, every) = LEFT_CHECKS;
            for _ in 0..times {
                std::thread::sleep(every);
                if app.clear_left_computer_use().unwrap_or(false) {
                    break;
                }
            }
        });
    }

    /// Remove what deleted agents left because it still ran, now that it does not: whether
    /// nothing is left. Only a folder with nothing but the program in it, of an id no agent has.
    pub(crate) fn clear_left_computer_use(&self) -> Result<bool> {
        let _saves = self.one_at_a_time();
        let only = |dir: &Path, name: &str| {
            let mut names = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name());
            names.next().is_some_and(|n| n == name) && names.next().is_none()
        };
        let mut none = true;
        for e in std::fs::read_dir(self.k.cfg.layout.agents()).into_iter().flatten().flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            let left = only(&e.path(), "config") && only(&e.path().join("config"), "computer-use");
            if !left || self.k.db.get::<Agent>(&id)?.is_some() {
                continue;
            }
            if self.computer_use_runs(&id) {
                none = false;
            } else {
                janus_base::layout::remove(&e.path());
            }
        }
        Ok(none)
    }
}

/// Getting the program, while it goes on; told to the agents' lines when it starts and ends, and
/// ended however it stops.
struct PrepareGuard<'a> {
    app: &'a Agents,
    ids: Vec<String>,
    outcome: Option<Failure>,
}

impl<'a> PrepareGuard<'a> {
    /// `None` when it goes on already.
    fn begin(app: &'a Agents, agents: &[Agent]) -> Option<Self> {
        let was = std::mem::replace(&mut *app.computer_use.preparing.lock().unwrap(), Preparing::Running);
        if matches!(was, Preparing::Running) {
            return None;
        }
        let ids: Vec<String> = agents.iter().map(|a| a.id.clone()).collect();
        app.tell_agents(ids.iter().map(String::as_str));
        let halfway = Failure {
            detail: "准备中途出错停止了".into(),
            fault: janus_base::problem::install::Fault::Unknown,
        };
        Some(PrepareGuard { app, ids, outcome: Some(halfway) })
    }

    fn finish(mut self, r: Result<()>) {
        self.outcome = r.err().map(|err| {
            let log = janus_base::util::file_tail(&self.app.computer_use_log(), 15);
            Failure { detail: format!("{err:#}"), fault: janus_base::problem::install::fault(&err, &log) }
        });
    }
}

impl Drop for PrepareGuard<'_> {
    fn drop(&mut self) {
        *self.app.computer_use.preparing.lock().unwrap() =
            Preparing::Ended { at: now_ms(), failure: self.outcome.take() };
        self.app.tell_agents(self.ids.iter().map(String::as_str));
    }
}

/// Whether `copy` is the same build of the program as `of` (`BUILD`), and what a session starts is there.
fn same_build(of: &Path, copy: &Path) -> bool {
    let build = |app: &Path| std::fs::read(app.join(BUILD)).ok();
    copy.join(CLIENT).is_file() && build(of).is_some_and(|b| Some(b) == build(copy))
}

/// Whether any process runs a program in `dir`; when that cannot be told, it is taken to. A pin is
/// not enough to tell on macOS: the program's background part is one for the whole Mac. A session joins the
/// one already running, another agent's or the person's own, and it stays some seconds after its last
/// session.
fn runs_from(dir: &Path) -> bool {
    let Ok(running) = janus_base::sys::running_programs() else { return true };
    let whole = dir.real_path().unwrap_or_else(|_| dir.to_path_buf());
    running.iter().any(|program| program.starts_with(dir) || program.starts_with(&whole))
}

/// Whether macOS confirms that `app` is OpenAI's program as they built it: whole, signed by them,
/// notarized by Apple, and the part a session starts too.
// @project-doc docs/operations/20261213-security_sources.md#computer_use
fn verified(app: &Path, log: &Path) -> Result<()> {
    let client = app.join(CLIENT);
    let client = client.ancestors().nth(3).context("no client")?;
    for (program, id) in [(app, "com.openai.sky.CUAService"), (client, "com.openai.sky.CUAService.cli")] {
        let also = format!(" and identifier \"{id}\" and notarized");
        if signed_by(program, TEAM, &also, &["--deep", "--check-notarization"], log).is_err() {
            bail!("下载的程序没有通过核对：不是 OpenAI 签名的原件，或没有经过 Apple 公证。已经删掉");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
