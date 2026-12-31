//! ACP runtimes, installed on demand into Janus home and upgraded in place.
//!
//! A runtime is a published npm package or the maker's own release (`Source`). It is installed the first time an
//! agent needs it, or from the Agents page, and each version gets its own directory:
//!
//! ```text
//! cache/runtimes/<id>/<version>/        the package and its node_modules
//! cache/runtimes/<id>/<version>/.janus-runtime.json
//! cache/runtimes/<id>/current -> <version>
//! ```
//!
//! A new version is installed in a staging directory and only becomes `current` once its entry
//! file exists, so a failed install leaves the working one alone. Sessions start from the resolved
//! version directory, so an upgrade never pulls files from under a running agent. A version
//! installed again takes the place of the copy there, but not while a session runs from it
//! (`put_in_place`). The previous version is kept for rolling back; older ones are removed.
//!
//! Installed runtimes are checked for a newer version on npm shortly after Janus starts and then
//! every few hours (`check_runtime_updates`); a newer one is installed and made current without
//! asking anyone. A version the person switched to by hand is pinned (`PinnedRuntime`): automatic
//! updates leave it alone until they resume them. The pin is in the database, so it outlives the
//! cache: a runtime whose files are gone is installed again in the pinned version.
//!
//! Pi's runtime is the exception (`Fixed`): `pi-acp` and Pi run in the versions Janus tested
//! together, with Janus's launcher and extension beside them, and change only with Janus.

pub(crate) mod jobs;
pub(crate) mod packed;
mod release;
pub use jobs::RuntimeState;
pub use packed::Packed;
pub use release::Release;
pub mod view;

use crate::Agents;
use crate::kinds::AgentKind;
use anyhow::{Context, Result, anyhow, bail};
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::sys::{Os, RealPath, npm, once_free, program, through_link};
use janus_base::util::now_ms;
use janus_base::zh;
use janus_kernel::Change;
use janus_kernel::assets::Assets;
use janus_store::{ConfigKind, Setting};
use jobs::{JobAction, JobGuard, JobView};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

/// How often installed runtimes are checked for a newer version.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// How long after start the first check waits, so it never holds up the start.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(45);

/// A kind of agent's runtime (`Profile::runtime`); the kind is its id, in its folder and its routes.
pub struct RuntimeDef {
    pub name: &'static str,
    /// Where it is installed from, and what a session runs.
    pub source: Source,
}

/// Where a runtime comes from, and what a session runs from an installed version.
pub enum Source {
    /// An ACP server on npm: the package's `bin` script, run with Janus's Node. Follows npm's
    /// newest version.
    Npm(&'static str),
    /// npm packages in the versions Janus tested together (Pi).
    Fixed(Fixed),
    /// The agent's own program on npm, built for each platform in a package of its own
    /// (`<package>-darwin-arm64`), which serves ACP itself: `program` in that package, started
    /// with `args`. `windows` is what its maker calls Windows there. Follows npm's newest version.
    NpmProgram { package: &'static str, windows: &'static str, program: &'static str, args: &'static [&'static str] },
    /// The agent's own program on npm, compressed in each platform's package and signed by its
    /// maker (Grok): Janus unpacks it into the version directory and keeps it once macOS confirms
    /// the signature (`Packed`). Follows npm's newest version.
    NpmPacked(Packed),
    /// The agent's own program from its maker's release server rather than npm (`Release`),
    /// started with `args`. Follows the newest release.
    Release(Release),
}

impl RuntimeDef {
    /// The npm package it is installed from (for a fixed runtime, the one whose `bin` runs);
    /// none for a program from its maker's release server.
    pub fn package(&self) -> Option<&'static str> {
        match &self.source {
            Source::Npm(package) | Source::NpmProgram { package, .. } => Some(package),
            Source::Fixed(f) => Some(f.package),
            Source::NpmPacked(p) => Some(p.package),
            Source::Release(_) => None,
        }
    }

    /// Whether it can be installed on `os`: a program there is no signature to check of is not.
    pub fn runs_on(&self, os: Os) -> bool {
        !matches!(&self.source, Source::NpmPacked(p) if !p.signed_on(os))
    }

    /// The versions Janus fixed, for a runtime that does not follow its source.
    pub fn fixed(&self) -> Option<&Fixed> {
        match &self.source {
            Source::Fixed(f) => Some(f),
            _ => None,
        }
    }

    /// What a session runs from its installed version's `entry` (`runtime_entry`), with `args`
    /// after it: an npm package's script under Janus's `node`, or the agent's own program.
    pub fn command(&self, entry: &Path, node: &str, args: &[&str]) -> (String, Vec<String>) {
        let args = args.iter().map(|a| a.to_string());
        match &self.source {
            Source::Npm(_) | Source::Fixed(_) => {
                (node.to_string(), std::iter::once(entry.written()).chain(args).collect())
            }
            Source::NpmProgram { .. } | Source::NpmPacked(_) | Source::Release(_) => (entry.written(), args.collect()),
        }
    }

    /// The arguments that start its ACP server: none for an npm script, which is one.
    pub fn acp_args(&self) -> &'static [&'static str] {
        match &self.source {
            Source::Npm(_) | Source::Fixed(_) => &[],
            Source::NpmProgram { args, .. } => args,
            Source::NpmPacked(p) => p.args,
            Source::Release(r) => r.args,
        }
    }
}

/// A runtime installed in the versions Janus tested, never updated from npm: a new combination
/// comes with a new Janus release.
pub struct Fixed {
    /// The package whose `bin` is the runtime's script.
    pub package: &'static str,
    /// The name of its version directory, and the version the app shows. It changes whenever any
    /// part below does, so a new release installs afresh instead of keeping an older directory.
    pub version: &'static str,
    /// Every package installed, `name@version`, the runtime's first.
    pub packages: &'static [&'static str],
    /// Janus's own files written beside them, from the files built into Janus: (name, content,
    /// executable).
    pub files: fn(&Assets) -> &'static [(&'static str, &'static str, bool)],
    /// Variables a session of it starts with, given the version directory and Janus's Node.
    pub env: fn(&Path, &str) -> Vec<(String, String)>,
}

/// Every runtime, each kind of agent's (`Profile::runtime`), with the kind it belongs to.
pub fn defs() -> impl Iterator<Item = (AgentKind, &'static RuntimeDef)> {
    AgentKind::ALL.iter().map(|kind| (*kind, kind.profile().runtime))
}

/// Held by a session started from a runtime version, for as long as it runs (`AgentSpec::pins`):
/// the version's files stay while a session still needs them, however many upgrades come. The same
/// for the agent's copy of the program that operates this computer (`Agents::hold_computer_use`).
#[derive(Debug)]
pub struct VersionPin {
    dir: PathBuf,
    pins: jobs::Pins,
}

/// The version of a runtime the person switched to by hand, one row a runtime (`configs` kind
/// `pinned_runtime`): automatic updates leave it alone. None means the runtime follows the newest.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PinnedRuntime {
    pub id: AgentKind,
    pub version: String,
}

impl Setting for PinnedRuntime {
    const KIND: ConfigKind = ConfigKind::PinnedRuntime;
    fn id(&self) -> &str {
        self.id.as_str()
    }
}

impl RuntimeState {
    /// Do `change` to `dir` unless a session holds it; none can take hold of it meanwhile. Whether
    /// it was done.
    pub(crate) fn unless_pinned<E: From<std::io::Error>>(
        &self,
        dir: &Path,
        change: impl FnOnce() -> Result<(), E>,
    ) -> Result<bool, E> {
        let pins = self.pins.lock().unwrap();
        if pins.contains_key(&dir.real_path()?) {
            return Ok(false);
        }
        change().map(|()| true)
    }

    pub(crate) fn pin(&self, dir: PathBuf) -> Arc<VersionPin> {
        *self.pins.lock().unwrap().entry(dir.clone()).or_default() += 1;
        Arc::new(VersionPin { dir, pins: self.pins.clone() })
    }

    fn in_use(&self, dir: &Path) -> bool {
        dir.real_path().is_ok_and(|d| self.pins.lock().unwrap().contains_key(&d))
    }
}

impl Drop for VersionPin {
    fn drop(&mut self) {
        let mut used = self.pins.lock().unwrap();
        if let Some(n) = used.get_mut(&self.dir) {
            *n -= 1;
            if *n == 0 {
                used.remove(&self.dir);
            }
        }
    }
}

/// Where a runtime is installed from, as `GET /api/runtimes` lists it.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SourceView {
    Npm { package: Option<&'static str> },
    Release { manifest: Option<String> },
}

/// One installed version, as `GET /api/runtimes` lists it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub version: String,
    pub installed_at: Option<i64>,
    #[serde(rename = "ref")]
    pub reference: Value,
    pub current: bool,
}

/// One runtime as `GET /api/runtimes` lists it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeView {
    pub id: AgentKind,
    pub name: &'static str,
    pub package: Option<&'static str>,
    pub source: SourceView,
    pub current: Option<String>,
    /// The versions installed, the one installed last first.
    pub versions: Vec<VersionView>,
    pub pinned: bool,
    pub fixed: bool,
    pub latest: Option<String>,
    pub checked_at: Option<i64>,
    pub update_available: bool,
    pub job: Option<JobView>,
    pub log: String,
}

impl Agents {
    fn runtimes_dir(&self) -> PathBuf {
        self.k.cfg.layout.runtimes()
    }

    fn runtime_dir(&self, kind: AgentKind) -> PathBuf {
        self.runtimes_dir().join(kind.as_str())
    }

    fn runtime_log(&self, kind: AgentKind) -> PathBuf {
        self.k.cfg.layout.runtime_log(kind.as_str())
    }

    /// The version directory `current` points to, if the runtime is installed.
    fn runtime_current(&self, kind: AgentKind) -> Option<PathBuf> {
        current_in(&self.runtime_dir(kind)).filter(|p| p.is_dir())
    }

    /// Whether the runtime is installed in a version sessions may start from: any, or for a fixed
    /// runtime the one this Janus fixed.
    pub(crate) fn runtime_ready(&self, kind: AgentKind) -> Option<PathBuf> {
        let want = kind.profile().runtime.fixed().map(|f| f.version);
        self.runtime_current(kind).filter(|dir| want.is_none_or(|v| dir.ends_with(v)))
    }

    /// The script a session of this runtime runs, and a pin that keeps its version installed
    /// while the session holds it.
    pub fn runtime_entry(&self, kind: AgentKind) -> Result<(PathBuf, Arc<VersionPin>)> {
        let d = kind.profile().runtime;
        let dir = self.runtime_ready(kind).ok_or_else(|| {
            anyhow!(zh!("{} 的运行组件还没有安装：在「设置 › Agent」中检查 Agent 会自动安装", d.name))
        })?;
        Ok((entry_in(d, &dir)?, self.runtime_state.pin(dir)))
    }

    /// The variables a session of `kind`'s runtime needs from the version it starts from (`entry`,
    /// as `runtime_entry` gave it): only a fixed runtime has any.
    pub fn runtime_env(&self, kind: AgentKind, entry: &Path) -> Vec<(String, String)> {
        let (Some(f), Some(dir)) = (kind.profile().runtime.fixed(), version_dir(entry)) else { return vec![] };
        (f.env)(dir, &self.k.cfg.node)
    }

    /// Whether the person pinned the current version: they switched to it by hand, and automatic
    /// updates leave it alone. The pin names the version they picked, and holds only while that
    /// version is current: any install that switches away ends it.
    fn runtime_pinned(&self, kind: AgentKind) -> bool {
        self.pinned_version(kind).is_some_and(|pin| self.runtime_version(kind) == Some(pin))
    }

    /// The version the person pinned, whether or not it is there.
    fn pinned_version(&self, kind: AgentKind) -> Option<String> {
        let pin = self.k.db.get::<PinnedRuntime>(kind.as_str());
        janus_base::config::logged(pin, "reading a runtime's pin").flatten().map(|p| p.version)
    }

    fn unpin_runtime(&self, kind: AgentKind) -> Result<()> {
        self.k.db.delete_config(ConfigKind::PinnedRuntime, kind.as_str())
    }

    /// The version `current` points to, if the runtime is installed.
    pub fn runtime_version(&self, kind: AgentKind) -> Option<String> {
        self.runtime_current(kind).and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
    }

    /// The versions installed, the one installed last first.
    fn installed_versions(&self, kind: AgentKind, current: Option<&str>) -> Vec<VersionView> {
        let mut versions: Vec<VersionView> = std::fs::read_dir(self.runtime_dir(kind))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir() && !e.path().is_symlink())
            .filter_map(|e| {
                let version = e.file_name().to_string_lossy().to_string();
                let meta: Value = std::fs::read_to_string(e.path().join(".janus-runtime.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())?;
                Some(VersionView {
                    current: current == Some(version.as_str()),
                    installed_at: meta["installedAt"].as_i64(),
                    reference: meta["ref"].clone(),
                    version,
                })
            })
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(v.installed_at.unwrap_or(0)));
        versions
    }

    /// Every runtime with its installed versions, the newest known version and the current job.
    pub fn runtimes(&self) -> Vec<RuntimeView> {
        let jobs = self.runtime_state.jobs();
        let latest = self.runtime_state.latest.lock().unwrap().clone();
        defs()
            .map(|(kind, d)| {
                let current = self.runtime_version(kind);
                let (newest, checked_at) = match d.fixed() {
                    Some(f) => (Some(f.version.to_string()), None),
                    None => latest.get(&kind).cloned().map_or((None, None), |(v, t)| (Some(v), Some(t))),
                };
                let update_available = match (&current, &newest) {
                    (Some(c), Some(n)) if d.fixed().is_some() => c != n,
                    (Some(c), Some(n)) => newer(n, c),
                    _ => false,
                };
                RuntimeView {
                    id: kind,
                    name: d.name,
                    package: d.package(),
                    source: match &d.source {
                        Source::Release(r) => SourceView::Release { manifest: (r.manifest)() },
                        _ => SourceView::Npm { package: d.package() },
                    },
                    versions: self.installed_versions(kind, current.as_deref()),
                    pinned: self.runtime_pinned(kind),
                    fixed: d.fixed().is_some(),
                    current,
                    latest: newest,
                    checked_at,
                    update_available,
                    job: jobs.get(&kind).map(jobs::Job::view),
                    log: janus_base::util::file_tail(&self.runtime_log(kind), 15),
                }
            })
            .collect()
    }

    /// Start installing in the background: a version (the body's, else the newest). When the person
    /// had pinned an older version, this resumes automatic updates: the pin goes first, and the
    /// newest version already on disk becomes current without downloading it again.
    pub fn start_runtime_install(self: &Arc<Self>, kind: AgentKind, version: Option<String>) -> Result<()> {
        let job = JobGuard::begin(self.clone(), kind, JobAction::Install)?;
        std::thread::spawn(move || {
            let r = job.app().install_requested(kind, version.as_deref());
            job.finish(r.as_ref().map(|v| format!("已安装 {v}")));
        });
        Ok(())
    }

    /// An install the person asked for, blocking. It ends a pin: the person went back to following
    /// the newest version (or picked one, which a later release still replaces). Not when nothing is
    /// installed, as after the cache was cleared: the pinned version is what is missing then
    /// (`restore_runtime`).
    fn install_requested(&self, kind: AgentKind, version: Option<&str>) -> Result<String> {
        if let Some(f) = kind.profile().runtime.fixed() {
            return self.install_runtime(kind, Some(f.version));
        }
        if version.is_none() && self.runtime_version(kind).is_none() {
            return self.restore_runtime(
                kind,
                |version| self.install_runtime(kind, version),
                |d, v| offered(&self.k.cfg.node, d, v),
            );
        }
        let resume = version.is_none() && self.runtime_pinned(kind);
        self.unpin_runtime(kind)?;
        if resume { self.resume_auto_updates(kind) } else { self.install_runtime(kind, version) }
    }

    /// Start installing the current version again in the background, for one whose files are broken:
    /// the newly downloaded copy takes the place of the one there. A pin stays.
    pub fn start_runtime_reinstall(self: &Arc<Self>, kind: AgentKind) -> Result<()> {
        let job = JobGuard::begin(self.clone(), kind, JobAction::Reinstall)?;
        std::thread::spawn(move || {
            let current = job.app().runtime_version(kind).context("还没有安装，没有可以重装的版本");
            let r = current.and_then(|v| job.app().install_runtime(kind, Some(&v)));
            job.finish(r.as_ref().map(|v| format!("已重新安装 {v}")));
        });
        Ok(())
    }

    /// Make the newest version current again after the person resumes automatic updates, downloading
    /// it only if it is not on disk (so an offline resume still works when it is); offline with no
    /// known newest, the latest installed version is used.
    fn resume_auto_updates(&self, kind: AgentKind) -> Result<String> {
        let known = self.runtime_state.latest.lock().unwrap().get(&kind).map(|(v, _)| v.clone());
        let newest = known.map(Ok).unwrap_or_else(|| self.latest_runtime_version(kind));
        match newest {
            Ok(v) => self.update_runtime(kind, &v),
            Err(err) => match self.newest_installed(kind) {
                Some(v) => {
                    switch_current(&self.runtime_dir(kind), &v)?;
                    self.runtime_note(kind, &format!("切换到 {v}（恢复自动更新，没能查询最新版本：{err:#}）"));
                    Ok(v)
                }
                None => Err(err),
            },
        }
    }

    fn runtime_version_installed(&self, kind: AgentKind, version: &str) -> bool {
        self.runtime_dir(kind).join(version).join(".janus-runtime.json").is_file()
    }

    /// The highest installed version by number, for a resume that cannot ask npm.
    fn newest_installed(&self, kind: AgentKind) -> Option<String> {
        self.installed_versions(kind, None).into_iter().map(|v| v.version).max_by(|a, b| {
            if newer(a, b) {
                std::cmp::Ordering::Greater
            } else if newer(b, a) {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
    }

    /// Make an installed version current again (roll back, or forward) and pin it: the person chose
    /// it, so automatic updates leave it alone until they resume them. It happens holding the
    /// runtime's job slot, so no install starts, or switches the version, halfway through.
    pub fn use_runtime_version(&self, kind: AgentKind, version: &str) -> Result<()> {
        if kind.profile().runtime.fixed().is_some() {
            bail!("这个运行组件的版本由 Janus 锁定，随 Janus 升级");
        }
        let dir = self.runtime_dir(kind);
        if version.contains('/') || version.starts_with('.') || !self.runtime_version_installed(kind, version) {
            bail!("没有安装这个版本：{version}");
        }
        {
            let mut jobs = self.runtime_state.slot(kind)?;
            switch_current(&dir, version)?;
            self.k.db.put(&PinnedRuntime { id: kind, version: version.into() }, now_ms())?;
            // The person picked a version: the last job's failure mark goes.
            jobs.remove(&kind);
        }
        self.runtime_note(kind, &format!("切换到 {version} 并固定，不再自动更新"));
        let _ = self.k.changes.send(Change::Runtimes);
        Ok(())
    }

    /// Install the runtime now unless it is there already; for the agent check, which an
    /// agent needs to pass before it is used. One whose program is gone is installed again
    /// (`restore_runtime`). An install already running (the person's, or an automatic update) is
    /// waited for rather than failed: it may be what installs it.
    pub fn ensure_runtime(&self, kind: AgentKind) -> Result<Option<String>> {
        self.ensure_runtime_with(
            kind,
            |version| self.install_runtime(kind, version),
            |d, v| offered(&self.k.cfg.node, d, v),
        )
    }

    /// `ensure_runtime`, with `install` and `offered` as `restore_runtime` takes them.
    fn ensure_runtime_with(
        &self,
        kind: AgentKind,
        install: impl Fn(Option<&str>) -> Result<String>,
        offered: impl FnOnce(&RuntimeDef, &str) -> Result<bool>,
    ) -> Result<Option<String>> {
        let d = kind.profile().runtime;
        let job = loop {
            if self.runtime_ready(kind).is_some_and(|dir| entry_in(d, &dir).is_ok()) {
                return Ok(None);
            }
            match JobGuard::begin(self, kind, JobAction::Install) {
                Ok(job) => break job,
                Err(_) => self.runtime_state.wait_idle(kind),
            }
        };
        let r = self.restore_runtime(kind, install, offered);
        job.finish(r.as_ref().map(|v| format!("已安装 {v}")));
        r.map(Some)
    }

    /// Install a runtime whose files are gone, all of them or some, with `install`: in the version it
    /// had, or the one the person pinned when nothing is left of it. The newest takes its place, which
    /// ends the pin, only when the source says it has that version no more (`offered`): after any other
    /// failure, or when the source cannot be asked, the choice stands for the next try.
    fn restore_runtime(
        &self,
        kind: AgentKind,
        install: impl Fn(Option<&str>) -> Result<String>,
        offered: impl FnOnce(&RuntimeDef, &str) -> Result<bool>,
    ) -> Result<String> {
        let d = kind.profile().runtime;
        let want = self.version_to_restore(kind);
        let done = install(want.as_deref());
        let (Err(err), Some(version), None) = (&done, want, d.fixed()) else { return done };
        // Turned down by Janus itself, before anything was asked of the source.
        if err.is::<janus_base::problem::install::Refused>() || !offered(d, &version).is_ok_and(|there| !there) {
            return done;
        }
        self.runtime_note(kind, &format!("下载源上已经没有 {version}，改装最新版本"));
        install(None)
    }

    /// The version to install when a runtime's files are gone, all of them or some; `None` for the
    /// newest.
    fn version_to_restore(&self, kind: AgentKind) -> Option<String> {
        match &kind.profile().runtime.source {
            Source::Fixed(f) => Some(f.version.to_string()),
            // It offers only its newest.
            Source::Release(_) => None,
            _ => self.runtime_version(kind).or_else(|| self.pinned_version(kind)),
        }
    }

    /// Make `version` current, for an update: downloaded only when it is not on disk already.
    fn update_runtime(&self, kind: AgentKind, version: &str) -> Result<String> {
        if !self.runtime_version_whole(kind, version) {
            return self.install_runtime(kind, Some(version));
        }
        self.make_current(kind, version)?;
        self.runtime_note(kind, &format!("切换到 {version}（已经装好，不用下载）"));
        Ok(version.to_string())
    }

    /// Whether `version` is installed with what a session runs in it.
    fn runtime_version_whole(&self, kind: AgentKind, version: &str) -> bool {
        self.runtime_version_installed(kind, version)
            && entry_in(kind.profile().runtime, &self.runtime_dir(kind).join(version)).is_ok()
    }

    fn runtime_note(&self, kind: AgentKind, line: &str) {
        note(&self.runtime_log(kind), line);
    }

    /// The newest version its source offers.
    fn latest_runtime_version(&self, kind: AgentKind) -> Result<String> {
        let v = newest_version(&self.k.cfg.node, kind)?;
        self.runtime_state.latest.lock().unwrap().insert(kind, (v.clone(), now_ms()));
        let _ = self.k.changes.send(Change::Runtimes);
        Ok(v)
    }

    /// Ask its source for the newest version of every installed runtime (blocking; run it off the async
    /// threads). A later version is installed and made current right away, as the runtime's `auto`
    /// job: nobody is asked and nothing pops up. A version the person pinned is left alone, and a
    /// failed lookup (offline, npm missing) is logged only — never shown as the runtime's job,
    /// since nobody asked for it. A failed install stays as the job's error and the next check
    /// tries again.
    // @project-doc docs/architecture/20261031-runtimes.md#update_check
    pub fn check_runtime_updates(&self) {
        self.refresh_fixed_runtimes();
        let newest = |kind| newest_version(&self.k.cfg.node, kind);
        self.check_runtime_updates_with(newest, |kind, version| self.update_runtime(kind, version));
    }

    /// A fixed runtime that an older Janus installed is replaced by this one's versions, as an
    /// automatic update; nothing is asked of npm.
    fn refresh_fixed_runtimes(&self) {
        for (kind, d) in defs() {
            let (Some(f), Some(current)) = (d.fixed(), self.runtime_version(kind)) else { continue };
            if current == f.version {
                continue;
            }
            let Ok(job) = JobGuard::begin(self, kind, JobAction::Auto) else { continue };
            let done = self.update_runtime(kind, f.version);
            job.finish(done.as_ref().map(|v| format!("已自动更新到 {v}")));
        }
    }

    fn check_runtime_updates_with(
        &self,
        newest: impl Fn(AgentKind) -> Result<String>,
        install: impl Fn(AgentKind, &str) -> Result<String>,
    ) {
        for (kind, _) in defs().filter(|(kind, d)| {
            d.fixed().is_none() && self.runtime_current(*kind).is_some() && !self.runtime_state.running(*kind)
        }) {
            match newest(kind) {
                Ok(v) => {
                    self.runtime_state.latest.lock().unwrap().insert(kind, (v.clone(), now_ms()));
                    let _ = self.k.changes.send(Change::Runtimes);
                    // Whether to update is decided holding the job slot, so a version the person
                    // picks meanwhile is never installed over.
                    let wanted = |app: &Agents| {
                        !app.runtime_pinned(kind) && newer(&v, &app.runtime_version(kind).unwrap_or_default())
                    };
                    let Ok(Some(job)) = JobGuard::begin_if(self, kind, JobAction::Auto, wanted) else { continue };
                    let done = install(kind, &v);
                    job.finish(done.as_ref().map(|v| format!("已自动更新到 {v}")));
                }
                Err(err) => janus_base::config::log(format!("{kind} runtime not checked for updates: {err:#}")),
            }
        }
    }

    // @project-doc docs/architecture/20261031-runtimes.md#install_steps
    /// Install a version in a staging directory, then make it current. Returns the version. Only that
    /// it installed is checked, not that it works: a bad version stays until the person switches back.
    fn install_runtime(&self, kind: AgentKind, version: Option<&str>) -> Result<String> {
        self.install_runtime_with(kind, version, |staging, log| self.fetch_runtime(kind, version, staging, log))
    }

    /// Download a version into `staging`, its output to `log`. Returns which one it is.
    fn fetch_runtime(&self, kind: AgentKind, version: Option<&str>, staging: &Path, log: &Path) -> Result<String> {
        let d = kind.profile().runtime;
        let package = match &d.source {
            Source::Release(r) => return release::install(r, version, staging, log),
            Source::Fixed(f) => f.package,
            Source::Npm(package) | Source::NpmProgram { package, .. } => package,
            Source::NpmPacked(p) => p.package,
        };
        check_node(&self.k.cfg.node, d.name)?;
        if let Source::NpmPacked(p) = &d.source {
            packed::check_signed_here(p, d.name)?;
        }
        std::fs::write(staging.join("package.json"), r#"{ "name": "janus-runtime", "private": true }"#)?;
        let specs: Vec<String> = match d.fixed() {
            Some(f) => f.packages.iter().map(|p| p.to_string()).collect(),
            None => vec![format!("{package}@{}", version.unwrap_or("latest"))],
        };
        npm_install(&self.k.cfg.node, staging, Npm::Packages(&specs), log)?;
        if let Source::NpmPacked(p) = &d.source {
            packed::unpack(p, &self.k.cfg.node, staging, log)?;
        }
        if let Some(f) = d.fixed() {
            write_fixed_files(f, self.k.assets, staging)?;
            return Ok(f.version.to_string());
        }
        let installed: Value = serde_json::from_str(&std::fs::read_to_string(
            staging.join("node_modules").join(package).join("package.json"),
        )?)?;
        installed["version"].as_str().context("运行组件清单里没有版本号").map(str::to_owned)
    }

    /// `install_runtime`, `fetch` downloading into the staging directory it is given.
    fn install_runtime_with(
        &self,
        kind: AgentKind,
        version: Option<&str>,
        fetch: impl FnOnce(&Path, &Path) -> Result<String>,
    ) -> Result<String> {
        let d = kind.profile().runtime;
        let dir = self.runtime_dir(kind);
        std::fs::create_dir_all(&dir)?;
        let log_path = self.runtime_log(kind);
        std::fs::create_dir_all(log_path.parent().unwrap())?;
        let staging = dir.join(format!(".staging-{}", now_ms()));
        // The log line names the version only: the app shows Janus's own lines in the failure
        // popover, and package names never belong in the interface.
        self.runtime_note(kind, &format!("开始安装 {}", version.unwrap_or("最新版本")));
        let placed = (|| {
            // Known before the download when the version is.
            if version.is_some_and(|v| self.runtime_state.in_use(&dir.join(v))) {
                return Err(in_use(d));
            }
            std::fs::create_dir_all(&staging)?;
            let v = fetch(&staging, &log_path)?;
            entry_in(d, &staging)?;
            std::fs::write(
                staging.join(".janus-runtime.json"),
                serde_json::to_vec_pretty(
                    &json!({ "id": kind, "version": v, "ref": v, "package": d.package(), "installedAt": now_ms() }),
                )?,
            )?;
            self.put_in_place(d, &staging, &dir.join(&v))?;
            Ok(v)
        })();
        // Gone already when it was put in place; else what failed, or the copy it replaced.
        let _ = janus_base::sys::remove_dir_all(&staging);
        let v = placed.inspect_err(|err| self.runtime_note(kind, &format!("安装失败：{err:#}")))?;
        self.make_current(kind, &v)?;
        self.runtime_note(kind, &format!("已安装 {v} 并设为当前版本"));
        Ok(v)
    }

    /// Put the version installed in `staging` at `target`. A copy there already changes places with
    /// it at once, unless a session runs from it: its files are never changed under one. A program of it that
    /// was just ended is waited for.
    fn put_in_place(&self, d: &RuntimeDef, staging: &Path, target: &Path) -> Result<()> {
        if !target.exists() {
            return Ok(janus_base::sys::rename(staging, target)?);
        }
        // Asked anew each time: a session may start from it meanwhile.
        let swap = || self.runtime_state.unless_pinned(target, || janus_base::sys::swap(staging, target));
        let swapped = once_free(swap).context("没能换上新的一份")?;
        if swapped { Ok(()) } else { Err(in_use(d)) }
    }

    /// Make installed version `v` the one sessions start from, keeping the one before it to switch
    /// back to.
    fn make_current(&self, kind: AgentKind, v: &str) -> Result<()> {
        let dir = self.runtime_dir(kind);
        let previous = through_link(|| std::fs::read_link(dir.join("current")))
            .ok()
            // The version folder's name: a link to a folder is a full path on Windows.
            .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
        // A version installed is followed again: a pin the person set on another version is over.
        if self.pinned_version(kind).as_deref() != Some(v) {
            self.unpin_runtime(kind)?;
        }
        // The same one again: the one before it is still that.
        if previous.as_deref() == Some(v) {
            return Ok(());
        }
        switch_current(&dir, v)?;
        prune(&dir, v, previous.as_deref(), &self.runtime_state);
        Ok(())
    }
}

/// What installing a version of `d` that sessions run from comes to.
fn in_use(d: &RuntimeDef) -> anyhow::Error {
    use janus_base::problem::install::{Fault, Refused};
    let message = zh!("还有会话在用 {} 的这个版本，没有替换它：等它们结束后再装一次", d.name);
    Refused { fault: Fault::InUse, message }.into()
}

/// Janus's own files of a fixed runtime, written into its staged version directory.
fn write_fixed_files(f: &Fixed, assets: &Assets, dir: &Path) -> Result<()> {
    for (name, body, executable) in (f.files)(assets) {
        let path = dir.join(name);
        std::fs::write(&path, body)?;
        if *executable {
            janus_base::sys::make_executable(&path)?;
        }
    }
    Ok(())
}

/// The version directory a runtime's entry script sits in: `<version>/node_modules/<package>/…`.
fn version_dir(entry: &Path) -> Option<&Path> {
    entry.ancestors().find(|a| a.file_name().is_some_and(|n| n == "node_modules")).and_then(Path::parent)
}

/// What a session runs inside an installed (or staged) version directory: an npm package's script,
/// from its package.json `bin`, or the agent's own program.
fn entry_in(d: &RuntimeDef, dir: &Path) -> Result<PathBuf> {
    let incomplete = || anyhow!(zh!("{} 的运行组件不完整（入口文件不存在）", d.name));
    if let Some(entry) = program_in(d, dir) {
        return entry.is_file().then_some(entry).ok_or_else(incomplete);
    }
    let package = d.package().ok_or_else(incomplete)?;
    let pkg_dir = dir.join("node_modules").join(package);
    let pkg: Value = serde_json::from_str(
        &std::fs::read_to_string(pkg_dir.join("package.json"))
            .with_context(|| zh!("{} 的运行组件不完整（缺少清单文件）", d.name))?,
    )?;
    let rel = match &pkg["bin"] {
        Value::String(s) => s.clone(),
        Value::Object(m) => {
            m.get(package).or_else(|| m.values().next()).and_then(Value::as_str).unwrap_or_default().to_string()
        }
        _ => pkg["main"].as_str().unwrap_or_default().to_string(),
    };
    let entry = pkg_dir.at(rel.trim_start_matches("./"));
    if rel.is_empty() || !entry.is_file() {
        return Err(incomplete());
    }
    Ok(entry)
}

/// Where the agent's own program is in a version directory, for a runtime that runs one rather
/// than an npm package's script.
pub(crate) fn program_in(d: &RuntimeDef, dir: &Path) -> Option<PathBuf> {
    match &d.source {
        Source::NpmProgram { package, windows, program: name, .. } => {
            Some(dir.join("node_modules").join(format!("{package}-{}", npm_platform(windows))).join(program(name)))
        }
        Source::NpmPacked(p) => Some(dir.join(program(p.program))),
        Source::Release(r) => Some(dir.join(program(r.program))),
        Source::Npm(_) | Source::Fixed(_) => None,
    }
}

/// This machine as npm names a platform package's suffix (`darwin-arm64`); `windows` is what the package's
/// maker calls Windows: `win32` as Node.js does, or a name of their own.
fn npm_platform(windows: &str) -> String {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => windows,
        other => other,
    };
    format!("{os}-{arch}")
}

/// The newest version of what the runtime follows: the version npm's `latest` tag points at for
/// its package, or its maker's newest release.
fn newest_version(node: &str, kind: AgentKind) -> Result<String> {
    let d = kind.profile().runtime;
    let v = match (&d.source, d.package()) {
        (Source::Release(r), _) => release::newest(r)?.version,
        (_, Some(package)) => run_text(npm(node).args(["view", package, "version"]))?.trim().to_string(),
        (_, None) => bail!("没有查到最新版本"),
    };
    if v.is_empty() {
        bail!("没有查到最新版本");
    }
    Ok(v)
}

/// Whether the runtime's package still has `version` on npm; an error when npm did not say.
fn offered(node: &str, d: &RuntimeDef, version: &str) -> Result<bool> {
    let package = d.package().context("只有 npm 上的运行组件能查有哪些版本")?;
    lists(&run_text(npm(node).args(["view", package, "versions", "--json"]))?, version)
}

/// Whether `version` is among a package's `versions` as `npm view --json` prints them: a list, or
/// the version itself when there is only one.
fn lists(versions: &str, version: &str) -> Result<bool> {
    match serde_json::from_str(versions).context("没有查到有哪些版本")? {
        Value::Array(all) if !all.is_empty() => Ok(all.iter().any(|v| v == version)),
        Value::String(only) => Ok(only == version),
        _ => bail!("没有查到有哪些版本"),
    }
}

/// Whether `id` names one of the install logs: a runtime's, or that of the program that operates
/// this Mac.
pub(crate) fn has_log(id: &str) -> bool {
    AgentKind::parse(id).is_some() || id == crate::computer_use::LOG
}

/// A line of Janus's own in an install log.
pub(crate) fn note(log: &Path, line: &str) {
    if let Ok(mut f) = janus_base::util::open_log(log) {
        let _ = writeln!(f, "== {} {line}", janus_base::config::utc(now_ms()));
    }
}

/// Whether version `a` comes after `b`, comparing the dotted numbers in turn (a pre-release
/// suffix is ignored). A version installed by hand that is ahead of npm's is not an update.
pub(crate) fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    parts(a) > parts(b)
}

/// Point `current` at `version`.
pub(crate) fn switch_current(dir: &Path, version: &str) -> Result<()> {
    Ok(janus_base::sys::lead_to(version, &dir.join("current"))?)
}

/// The version directory `current` in `dir` points to; none when there is no such link or it leads nowhere.
pub(crate) fn current_in(dir: &Path) -> Option<PathBuf> {
    through_link(|| dir.join("current").real_path()).ok()
}

/// Keep the current and the previous version, and any a session still runs from; remove older ones
/// and leftover staging dirs. A pinned version is the current one, so it stays too.
pub(crate) fn prune(dir: &Path, current: &str, previous: Option<&str>, state: &RuntimeState) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == "current" || name == current || Some(name.as_str()) == previous || state.in_use(&e.path()) {
            continue;
        }
        let stale_staging = name.starts_with(".staging-") || name.starts_with(".current-");
        if e.path().is_symlink() {
            if stale_staging {
                let _ = janus_base::sys::remove_link(&e.path());
            }
        } else if stale_staging {
            let _ = janus_base::sys::remove_dir_all(e.path());
        } else if e.path().join(".janus-runtime.json").is_file() {
            // Moved first: what cannot go yet (on Windows, a program still running) is then no version
            // with half its files, and the next time has it go.
            let gone = dir.join(format!(".staging-gone-{name}"));
            if janus_base::sys::rename(e.path(), &gone).is_ok() {
                let _ = janus_base::sys::remove_dir_all(gone);
            }
        }
    }
}

/// Whether `node` is new enough for a runtime component of `what` (a runtime, the steward).
/// The floor is 22.19, Pi's minimum.
pub fn check_node(node: &str, what: &str) -> Result<()> {
    use janus_base::problem::install::{Fault, Refused};
    let out = run_text(Command::new(node).arg("--version")).map_err(|_| Refused {
        fault: Fault::NodeMissing,
        message: format!("找不到 Node（{node}），安装 {what} 的运行组件需要它"),
    })?;
    let v: Vec<u64> = out.trim().trim_start_matches('v').split('.').filter_map(|x| x.parse().ok()).collect();
    let old = match v.as_slice() {
        [major, minor, ..] => *major < 22 || (*major == 22 && *minor < 19),
        _ => true,
    };
    if old {
        return Err(Refused {
            fault: Fault::NodeTooOld,
            message: format!("Node 版本 {} 太旧，运行组件需要 Node 22.19 以上", out.trim()),
        }
        .into());
    }
    Ok(())
}

pub(crate) fn run_text(cmd: &mut Command) -> Result<String> {
    let out = cmd.start_output().with_context(|| format!("无法运行 {:?}", cmd.get_program()))?;
    if !out.status.success() {
        bail!("{:?} 失败：{}", cmd.get_program(), janus_base::sys::decoded(&out.stderr).trim());
    }
    Ok(janus_base::sys::decoded(&out.stdout))
}

/// What `npm_install` installs into its folder.
pub enum Npm<'a> {
    /// Exactly what the folder's `package-lock.json` pins (`npm ci`).
    Lockfile,
    /// These package specs (`npm install`).
    Packages(&'a [String]),
}

/// Every npm install Janus runs: production dependencies only, and never a package's install or
/// lifecycle scripts (they are not what Janus runs, and an update would otherwise execute
/// package-provided code at install time). Optional dependencies stay: the agents' own programs come
/// in them, one package per platform. It runs in Janus's own environment, for the person's npm
/// settings and proxies, with the npm that comes with `node`. Output goes to `log`, as with `logged`.
pub fn npm_install(node: &str, dir: &Path, what: Npm, log: &Path) -> Result<()> {
    let mut cmd = npm(node);
    match what {
        Npm::Lockfile => cmd.arg("ci"),
        Npm::Packages(specs) => cmd.arg("install").args(specs),
    };
    logged(cmd.args(["--omit=dev", "--ignore-scripts", "--no-audit", "--no-fund"]).current_dir(dir), log)
}

/// Run a step of an install with its output appended to the runtime's log. The command line and
/// what it prints stay in the log (the person can open it from the failure popover); the error
/// itself names no tool or package, because the app shows it in the interface.
pub(crate) fn logged(cmd: &mut Command, log: &Path) -> Result<()> {
    let line = format!(
        "$ {:?} {}",
        cmd.get_program(),
        cmd.get_args().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")
    );
    let mut f = janus_base::util::open_log(log)?;
    writeln!(f, "{line}")?;
    let status =
        cmd.stdin(Stdio::null()).stdout(f.try_clone()?).stderr(f).start_status().with_context(|| "无法运行安装工具")?;
    if !status.success() {
        bail!("安装命令失败（exit {}），详见 {}", status.code().unwrap_or(-1), log.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::AgentKind::{Claude, Opencode, Pi};
    use janus_base::sys::script;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[test]
    fn versions_switch_atomically_and_old_ones_are_pruned() {
        let dir = janus_base::testkit::scratch::dir("runtimes");
        for v in ["1.0.0", "1.1.0", "1.2.0"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
            std::fs::write(dir.join(v).join(".janus-runtime.json"), "{}").unwrap();
        }
        std::fs::create_dir_all(dir.join(".staging-1")).unwrap();
        switch_current(&dir, "1.1.0").unwrap();
        switch_current(&dir, "1.2.0").unwrap();
        assert_eq!(dir.join("current").real_path().unwrap(), dir.join("1.2.0").real_path().unwrap());
        prune(&dir, "1.2.0", Some("1.1.0"), &RuntimeState::default());
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["1.1.0", "1.2.0", "current"], "the previous version stays for rolling back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A version a session still runs from survives the clean-up, however old it is, and goes
    /// once that session ends.
    #[test]
    fn a_version_in_use_is_not_pruned() {
        let dir = janus_base::testkit::scratch::dir("runtimes-pin");
        for v in ["1.0.0", "1.1.0", "1.2.0"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
            std::fs::write(dir.join(v).join(".janus-runtime.json"), "{}").unwrap();
        }
        let state = RuntimeState::default();
        let session = state.pin(dir.join("1.0.0").real_path().unwrap());
        prune(&dir, "1.2.0", Some("1.1.0"), &state);
        assert!(!RuntimeState::default().in_use(&dir.join("1.0.0")), "pins belong to one Janus, not to the process");
        assert!(dir.join("1.0.0").is_dir(), "a running session keeps its version");
        drop(session);
        prune(&dir, "1.2.0", Some("1.1.0"), &state);
        assert!(!dir.join("1.0.0").exists(), "once the session ends the version goes");
        assert!(dir.join("1.1.0").is_dir() && dir.join("1.2.0").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_later_version_is_an_update() {
        assert!(newer("0.108.0", "0.107.3"));
        assert!(newer("1.0.0", "0.99.9"));
        assert!(newer("2.10.0", "2.9.0"), "numbers, not text");
        assert!(!newer("0.107.0", "0.107.0"));
        assert!(!newer("0.107.0", "9.9.9"), "a version ahead of npm's is not an update");
        assert!(!newer("1.2.0-beta.1", "1.2.0"));
    }

    /// One runtime as `GET /api/runtimes` lists it.
    fn listed(app: &Arc<Agents>, id: &str) -> Value {
        serde_json::to_value(app.runtimes())
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
            .clone()
    }

    /// Files of `version` put in `dir`, as a download would leave them, the script saying `body`.
    fn write_version(dir: &Path, kind: AgentKind, version: &str, body: &str) -> Result<String> {
        let pkg = dir.join("node_modules").join(kind.profile().runtime.package().unwrap());
        std::fs::create_dir_all(&pkg)?;
        std::fs::write(pkg.join("package.json"), json!({ "version": version, "bin": "./index.js" }).to_string())?;
        std::fs::write(pkg.join("index.js"), body)?;
        Ok(version.to_string())
    }

    /// An installed version on disk, as an earlier install would have left it.
    fn add_version(app: &Arc<Agents>, id: &str, version: &str) {
        let dir = app.runtimes_dir().join(id).join(version);
        write_version(&dir, AgentKind::parse(id).unwrap(), version, "on disk").unwrap();
        std::fs::write(
            dir.join(".janus-runtime.json"),
            json!({ "id": id, "version": version, "ref": version, "installedAt": now_ms() }).to_string(),
        )
        .unwrap();
    }

    /// The periodic check asks about installed runtimes with no job running, and a later version is
    /// installed as the runtime's `auto` job. The same version starts nothing, a failed lookup only
    /// logs, and a pinned runtime is left alone.
    #[test]
    fn a_later_version_is_installed_automatically() {
        let dir = janus_base::testkit::scratch::dir("runtime-updates");
        let app = crate::testkit::agents(&dir);
        // The test app's stand-in runtimes are installed as 9.9.9; remove all but one following
        // updates to see them skipped.
        for id in ["codex", "opencode", "antigravity", "grok"] {
            janus_base::sys::remove_link(&app.runtimes_dir().join(id).join("current")).unwrap();
        }
        let asked = Mutex::new(vec![]);
        let installed = Mutex::new(vec![]);
        let mut heard = app.k.changes.subscribe();
        app.check_runtime_updates_with(
            |kind| {
                asked.lock().unwrap().push(kind.as_str());
                Ok("10.0.0".into())
            },
            |kind, v| {
                installed.lock().unwrap().push((kind.to_string(), v.to_string()));
                Ok(v.to_string())
            },
        );
        assert_eq!(*asked.lock().unwrap(), ["claude"], "a runtime that is not installed is not checked");
        assert_eq!(*installed.lock().unwrap(), [("claude".to_string(), "10.0.0".to_string())]);
        let claude = listed(&app, "claude");
        assert_eq!((claude["latest"].as_str(), claude["updateAvailable"].as_bool()), (Some("10.0.0"), Some(true)));
        assert!(claude["checkedAt"].is_i64());
        assert_eq!((claude["job"]["action"].as_str(), claude["job"]["state"].as_str()), (Some("auto"), Some("ok")));
        assert!(claude["job"]["ended"].is_i64());
        let mut notices = 0;
        while let Ok(Change::Runtimes) = heard.try_recv() {
            notices += 1;
        }
        assert_eq!(notices, 3, "the app hears of the newer version, the update's start and its end");

        // The installed version is the newest: nothing starts.
        app.check_runtime_updates_with(
            |_| Ok("9.9.9".into()),
            |kind, v| {
                installed.lock().unwrap().push((kind.to_string(), v.to_string()));
                Ok(v.to_string())
            },
        );
        assert_eq!(installed.lock().unwrap().len(), 1, "the newest version starts nothing");
        assert_eq!(listed(&app, "claude")["updateAvailable"], false);

        // A lookup that fails keeps what was known and starts nothing.
        app.check_runtime_updates_with(|_| bail!("offline"), |_, _| panic!("nothing to install"));
        assert_eq!(listed(&app, "claude")["latest"], "9.9.9", "a failed lookup keeps what was known");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An automatic install that fails leaves the working version current and the failure on the
    /// job, for the card to show; it is not retried until the next check.
    #[test]
    fn a_failed_automatic_install_keeps_the_version_and_records_the_failure() {
        let dir = janus_base::testkit::scratch::dir("runtime-auto-failed");
        let app = crate::testkit::agents(&dir);
        app.check_runtime_updates_with(
            |kind| Ok(if kind == AgentKind::Claude { "10.0.0" } else { "9.9.9" }.into()),
            |_, _| bail!("离线"),
        );
        let claude = listed(&app, "claude");
        assert_eq!(claude["current"], "9.9.9", "the working version stays current");
        assert_eq!(claude["job"]["state"], "error");
        assert_eq!(claude["job"]["action"], "auto");
        assert!(claude["job"]["detail"].as_str().unwrap().contains("离线"));
        assert_eq!(claude["pinned"], false, "a failed update does not pin anything");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pin(app: &Agents, version: &str) {
        app.k.db.put(&PinnedRuntime { id: Claude, version: version.into() }, 1).unwrap();
    }

    /// A pin naming a version that is not the current one is no pin while another is: the runtime
    /// is listed as not pinned and a newer version installs as usual, so it never sits unpinned yet
    /// never updated.
    #[test]
    fn a_pin_naming_another_version_is_ignored() {
        let dir = janus_base::testkit::scratch::dir("runtime-stale-pin");
        let app = crate::testkit::agents(&dir);
        pin(&app, "8.0.0");
        assert_eq!(listed(&app, "claude")["pinned"], false);
        add_version(&app, "claude", "9.0.0");
        pin(&app, "9.0.0");
        assert_eq!(listed(&app, "claude")["pinned"], false, "an installed version that is not current");
        let installed = Mutex::new(vec![]);
        app.check_runtime_updates_with(
            |kind| Ok(if kind == AgentKind::Claude { "10.0.0" } else { "9.9.9" }.into()),
            |kind, v| {
                installed.lock().unwrap().push((kind.to_string(), v.to_string()));
                Ok(v.to_string())
            },
        );
        assert_eq!(*installed.lock().unwrap(), [("claude".to_string(), "10.0.0".to_string())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Switching back waits for no install: while one runs it is turned down, so the version an
    /// install makes current and the one the person picks never cross.
    #[test]
    fn a_version_is_not_switched_while_an_install_runs() {
        let dir = janus_base::testkit::scratch::dir("runtime-use-busy");
        let app = crate::testkit::agents(&dir);
        add_version(&app, "claude", "8.0.0");
        let job = JobGuard::begin(&*app, Claude, JobAction::Auto).unwrap();
        assert!(app.use_runtime_version(Claude, "8.0.0").unwrap_err().to_string().contains("正在更新"));
        job.finish(Ok("完成".into()));
        app.use_runtime_version(Claude, "8.0.0").unwrap();
        assert_eq!(listed(&app, "claude")["pinned"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The agent check needs the runtime while an install of it is already running (the person
    /// pressed install, or an update started): it waits for that one instead of failing, and the
    /// check passes once it has installed the runtime.
    #[test]
    fn ensuring_a_runtime_waits_for_the_install_already_running() {
        let dir = janus_base::testkit::scratch::dir("runtime-ensure-wait");
        let app = crate::testkit::agents(&dir);
        let current = app.runtimes_dir().join("claude").join("current");
        janus_base::sys::remove_link(&current).unwrap();
        let job = JobGuard::begin(app.clone(), Claude, JobAction::Install).unwrap();
        let installer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            janus_base::sys::link("9.9.9", job.app().runtime_dir(Claude).join("current")).unwrap();
            job.finish(Ok("已安装 9.9.9".into()));
        });
        assert_eq!(app.ensure_runtime(Claude).unwrap(), None, "the install that ran put it in place");
        installer.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the script a session of Claude's runtime runs says.
    fn runs(app: &Agents) -> String {
        std::fs::read_to_string(app.runtime_entry(Claude).unwrap().0).unwrap()
    }

    fn leftovers(app: &Agents) -> Vec<String> {
        let names = std::fs::read_dir(app.runtime_dir(Claude)).unwrap().flatten();
        names.map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with('.')).collect()
    }

    /// Installing the version already there again puts the new download in its place; one that
    /// fails, or comes without what a session runs, leaves the copy that was there.
    #[test]
    fn installing_a_version_again_uses_the_new_download() {
        let dir = janus_base::testkit::scratch::dir("runtime-reinstall");
        let app = crate::testkit::agents(&dir);
        add_version(&app, "claude", "8.0.0");
        let install = |body: &'static str| {
            app.install_runtime_with(Claude, Some("10.0.0"), |to, _| write_version(to, Claude, "10.0.0", body))
        };
        install("broken").unwrap();
        assert_eq!(runs(&app), "broken");
        install("good").unwrap();
        assert_eq!(runs(&app), "good", "the copy just downloaded");
        assert_eq!(listed(&app, "claude")["current"], "10.0.0");

        app.install_runtime_with(Claude, Some("10.0.0"), |_, _| bail!("离线")).unwrap_err();
        let empty = app.install_runtime_with(Claude, Some("10.0.0"), |_, _| Ok("10.0.0".into())).unwrap_err();
        assert!(empty.to_string().contains("不完整"), "{empty}");
        assert_eq!(runs(&app), "good", "a failed install leaves it alone");
        assert_eq!(leftovers(&app), Vec::<String>::new());
        let versions = listed(&app, "claude")["versions"].to_string();
        assert!(versions.contains("9.9.9"), "the one before stays for switching back: {versions}");
    }

    /// A session keeps the files it started from: while one runs from the version, installing it
    /// again changes nothing and says why, before downloading; once it has ended, it goes through.
    #[test]
    fn a_version_in_use_is_not_replaced_under_its_session() {
        let dir = janus_base::testkit::scratch::dir("runtime-reinstall-in-use");
        let app = crate::testkit::agents(&dir);
        app.install_runtime_with(Claude, None, |to, _| write_version(to, Claude, "10.0.0", "old")).unwrap();
        let (entry, session) = app.runtime_entry(Claude).unwrap();
        let err =
            app.install_runtime_with(Claude, Some("10.0.0"), |_, _| panic!("downloaded for nothing")).unwrap_err();
        assert!(err.to_string().contains("还有会话在用"), "{err}");
        // Which version it is may only be known once downloaded.
        let err =
            app.install_runtime_with(Claude, None, |to, _| write_version(to, Claude, "10.0.0", "new")).unwrap_err();
        assert!(err.to_string().contains("还有会话在用"), "{err}");
        assert_eq!(std::fs::read_to_string(&entry).unwrap(), "old", "not changed under the session");
        assert_eq!(leftovers(&app), Vec::<String>::new());
        // Another version is no concern of that session's.
        app.install_runtime_with(Claude, Some("10.1.0"), |to, _| write_version(to, Claude, "10.1.0", "next")).unwrap();
        assert_eq!((std::fs::read_to_string(&entry).unwrap().as_str(), runs(&app).as_str()), ("old", "next"));
        drop(session);
        app.install_runtime_with(Claude, Some("10.0.0"), |to, _| write_version(to, Claude, "10.0.0", "new")).unwrap();
        assert_eq!(runs(&app), "new");
    }

    /// The runtime `id` as `GET /api/runtimes` gives it.
    fn dressed(app: &Agents, id: &str) -> Value {
        let all = serde_json::to_value(view::dress(app.runtimes(), now_ms(), janus_base::lang::Lang::Zh)).unwrap();
        all.as_array().unwrap().iter().find(|a| a["id"] == id).unwrap().clone()
    }

    /// 「重新安装」 is the current version's, a fixed runtime's too: refused while a session runs
    /// from it, and failing or not, one the person pinned stays pinned and the retry is the same.
    #[test]
    fn the_current_version_is_installed_again_pinned_or_fixed() {
        let dir = janus_base::testkit::scratch::dir("runtime-reinstall-current");
        let app = crate::testkit::agents(&dir);
        app.use_runtime_version(Claude, "9.9.9").unwrap();
        for kind in [Claude, Pi] {
            let again = || {
                app.start_runtime_reinstall(kind).unwrap();
                app.runtime_state.wait_idle(kind);
                dressed(&app, kind.as_str())
            };
            let before = app.runtime_version(kind);
            let (_, session) = app.runtime_entry(kind).unwrap();
            let shown = again();
            assert_eq!(shown["job"]["action"], "reinstall");
            assert!(shown["line"]["problem"]["title"].as_str().unwrap().contains("还有会话在用"), "{shown}");
            assert_eq!(
                (&shown["line"]["state"], &shown["line"]["retry"]),
                (&json!("installFailed"), &json!("reinstall"))
            );
            drop(session);
            // The test app runs `python3` as Node: refused where the download would start.
            assert_eq!(again()["line"]["problem"]["title"], "Node 版本太旧了");
            assert_eq!((app.runtime_version(kind), app.runtime_pinned(kind)), (before, kind == Claude));
        }
        let fixed = Pi.profile().runtime.fixed().unwrap().version;
        app.install_runtime_with(Pi, Some(fixed), |to, _| write_version(to, Pi, fixed, "new")).unwrap();
        assert_eq!(std::fs::read_to_string(app.runtime_entry(Pi).unwrap().0).unwrap(), "new");
    }

    /// Checking an Agent installs its runtime again when what a session runs is gone from it: the
    /// same version, still pinned when the person pinned it. One that is whole is left alone.
    #[test]
    fn a_check_reinstalls_a_runtime_whose_program_is_gone() {
        let dir = janus_base::testkit::scratch::dir("runtime-ensure-broken");
        let app = crate::testkit::agents(&dir);
        app.install_runtime_with(Claude, None, |to, _| write_version(to, Claude, "10.0.0", "old")).unwrap();
        add_version(&app, "claude", "11.0.0");
        app.use_runtime_version(Claude, "10.0.0").unwrap();
        let fetched = Mutex::new(vec![]);
        let ensure = || {
            app.ensure_runtime_with(
                Claude,
                |version| {
                    fetched.lock().unwrap().push(version.map(str::to_owned));
                    app.install_runtime_with(Claude, version, |to, _| {
                        write_version(to, Claude, version.unwrap(), "new")
                    })
                },
                |_, _| panic!("nothing failed"),
            )
        };
        assert_eq!(ensure().unwrap(), None);
        assert!(fetched.lock().unwrap().is_empty(), "whole: nothing to install");
        std::fs::remove_file(app.runtime_entry(Claude).unwrap().0).unwrap();
        assert_eq!(ensure().unwrap().as_deref(), Some("10.0.0"));
        assert_eq!(*fetched.lock().unwrap(), [Some("10.0.0".to_string())]);
        assert_eq!((runs(&app).as_str(), listed(&app, "claude")["pinned"].as_bool()), ("new", Some(true)));
    }

    /// The person's choice outlives the cache: with every runtime gone, a check installs the pinned
    /// version again, still pinned, and so does the install they ask for.
    #[test]
    fn a_pin_outlives_the_cache() {
        let dir = janus_base::testkit::scratch::dir("runtime-pin-no-cache");
        let app = crate::testkit::agents(&dir);
        app.use_runtime_version(Claude, "9.9.9").unwrap();
        let clear = || std::fs::remove_dir_all(app.runtimes_dir()).unwrap();
        let put = |version: Option<&str>| {
            app.install_runtime_with(Claude, version, |to, _| write_version(to, Claude, version.unwrap(), "again"))
        };
        clear();
        assert_eq!(listed(&app, "claude")["pinned"], false, "nothing is installed");
        assert_eq!(
            app.ensure_runtime_with(Claude, put, |_, _| panic!("nothing failed")).unwrap().as_deref(),
            Some("9.9.9")
        );
        assert_eq!(listed(&app, "claude")["pinned"], true);

        // The test app runs `python3` as Node, so nothing downloads: the choice is kept.
        clear();
        app.install_requested(Claude, None).unwrap_err();
        let log = std::fs::read_to_string(app.runtime_log(Claude)).unwrap();
        let tried: Vec<&str> = log.lines().filter_map(|l| l.split("开始安装 ").nth(1)).collect();
        assert_eq!(tried, ["9.9.9", "9.9.9"], "never the newest instead");
        assert_eq!(app.pinned_version(Claude).as_deref(), Some("9.9.9"), "a failed install ends no pin");
        app.install_runtime_with(Claude, None, |to, _| write_version(to, Claude, "10.0.0", "new")).unwrap();
        assert_eq!(app.pinned_version(Claude), None, "another version is there now");
    }

    /// A pinned version that does not install gives way to the newest only when its source says it is
    /// gone: offline, or with the version still there, the failure comes back and the pin stays. The
    /// pin ends only once the newest is installed.
    #[test]
    fn a_pin_gives_way_only_to_a_version_that_is_gone() {
        let dir = janus_base::testkit::scratch::dir("runtime-pin-gone");
        let app = crate::testkit::agents(&dir);
        app.use_runtime_version(Claude, "9.9.9").unwrap();
        std::fs::remove_dir_all(app.runtimes_dir()).unwrap();
        let tried = Mutex::new(vec![]);
        let ensure = |newest: Option<&'static str>, there: Option<bool>| {
            tried.lock().unwrap().clear();
            let install = |version: Option<&str>| {
                tried.lock().unwrap().push(version.map(str::to_owned));
                app.install_runtime_with(Claude, version, |to, _| match (version, newest) {
                    (None, Some(v)) => write_version(to, Claude, v, "newest"),
                    _ => bail!("安装命令失败"),
                })
            };
            app.ensure_runtime_with(Claude, install, |_, version| {
                assert_eq!(version, "9.9.9");
                there.context("offline")
            })
        };
        let pinned = || app.pinned_version(Claude);
        for there in [None, Some(true)] {
            assert_eq!(ensure(Some("10.0.0"), there).unwrap_err().to_string(), "安装命令失败");
            assert_eq!(*tried.lock().unwrap(), [Some("9.9.9".to_string())]);
            assert_eq!(pinned().as_deref(), Some("9.9.9"));
        }
        ensure(None, Some(false)).unwrap_err();
        assert_eq!(tried.lock().unwrap().len(), 2);
        assert_eq!(pinned().as_deref(), Some("9.9.9"), "the newest did not install either");

        assert_eq!(ensure(Some("10.0.0"), Some(false)).unwrap().as_deref(), Some("10.0.0"));
        assert_eq!((runs(&app).as_str(), pinned()), ("newest", None));
        let log = std::fs::read_to_string(app.runtime_log(Claude)).unwrap();
        assert!(log.contains("下载源上已经没有 9.9.9，改装最新版本"), "{log}");
    }

    /// Only a list of versions says that one is gone.
    #[test]
    fn a_version_is_gone_only_when_a_list_lacks_it() {
        assert!(lists(r#"["1.0.0", "1.0.1"]"#, "1.0.1").unwrap());
        assert!(!lists(r#"["1.0.0", "1.0.10"]"#, "1.0.1").unwrap());
        assert!(lists(r#""1.0.1""#, "1.0.1").unwrap() && !lists(r#""1.0.0""#, "1.0.1").unwrap());
        for unclear in ["", "[]", "null", r#"{"error":{"code":"E404"}}"#, "<html>"] {
            assert!(lists(unclear, "1.0.1").is_err(), "{unclear}");
        }
    }

    /// An automatic update to a version already on disk switches to it without downloading it.
    #[test]
    fn an_update_already_on_disk_is_not_downloaded_again() {
        let dir = janus_base::testkit::scratch::dir("runtime-update-on-disk");
        let app = crate::testkit::agents(&dir);
        add_version(&app, "claude", "10.0.0");
        app.update_runtime(Claude, "10.0.0").unwrap();
        assert_eq!((runs(&app).as_str(), app.runtime_version(Claude).as_deref()), ("on disk", Some("10.0.0")));
    }

    /// A runtime with a job running is not checked at all, so a manual install and an automatic
    /// one never overlap.
    #[test]
    fn an_runtime_with_a_job_running_is_not_checked() {
        let dir = janus_base::testkit::scratch::dir("runtime-busy");
        let app = crate::testkit::agents(&dir);
        let job = JobGuard::begin(&*app, Claude, JobAction::Install).unwrap();
        let asked = Mutex::new(vec![]);
        app.check_runtime_updates_with(
            |kind| {
                asked.lock().unwrap().push(kind.as_str());
                Ok(if kind == Claude { "10.0.0" } else { "9.9.9" }.into())
            },
            |_, _| panic!("a running job is left alone"),
        );
        assert_eq!(*asked.lock().unwrap(), ["codex", "opencode", "antigravity", "grok"], "the busy runtime is skipped");
        job.finish(Ok("完成".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `use` pins the version: the check records the newest but neither installs nor switches, and
    /// a restart reads the pin back.
    #[test]
    fn a_version_the_person_picked_is_pinned_and_survives_a_restart() {
        let dir = janus_base::testkit::scratch::dir("runtime-pinned");
        let app = crate::testkit::agents(&dir);
        add_version(&app, "claude", "10.0.0");
        app.use_runtime_version(Claude, "9.9.9").unwrap();
        let claude = listed(&app, "claude");
        assert_eq!((claude["current"].as_str(), claude["pinned"].as_bool()), (Some("9.9.9"), Some(true)));
        assert_eq!(app.pinned_version(Claude).as_deref(), Some("9.9.9"));
        assert!(claude["job"].is_null(), "picking a version clears the last job's failure mark");

        app.check_runtime_updates_with(
            |kind| Ok(if kind == AgentKind::Claude { "11.0.0" } else { "9.9.9" }.into()),
            |_, _| panic!("a pinned runtime is left alone"),
        );
        let claude = listed(&app, "claude");
        assert_eq!(
            (claude["current"].as_str(), claude["latest"].as_str(), claude["updateAvailable"].as_bool()),
            (Some("9.9.9"), Some("11.0.0"), Some(true)),
            "the newest version is still recorded, for resuming later"
        );
        assert_eq!(claude["pinned"], true);

        // A restart keeps the person's choice: the pin is in the database, not in the process.
        drop(app);
        let app = crate::testkit::agents(&dir);
        let claude = listed(&app, "claude");
        assert_eq!((claude["current"].as_str(), claude["pinned"].as_bool()), (Some("9.9.9"), Some(true)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `install {}` on a pinned runtime resumes automatic updates: the pin goes and the newest
    /// version already on disk is switched to, without downloading it again.
    #[test]
    fn install_resumes_automatic_updates_from_the_newest_installed_version() {
        let dir = janus_base::testkit::scratch::dir("runtime-resume");
        let app = crate::testkit::agents(&dir);
        add_version(&app, "claude", "10.0.0");
        app.use_runtime_version(Claude, "9.9.9").unwrap();
        // The newest known version is the one on disk.
        app.check_runtime_updates_with(
            |kind| Ok(if kind == AgentKind::Claude { "10.0.0" } else { "9.9.9" }.into()),
            |_, _| panic!("pinned"),
        );
        app.install_requested(Claude, None).unwrap();
        assert_eq!(app.runtime_version(Claude).as_deref(), Some("10.0.0"));
        assert_eq!(app.pinned_version(Claude), None);
        let claude = listed(&app, "claude");
        assert_eq!((claude["current"].as_str(), claude["pinned"].as_bool()), (Some("10.0.0"), Some(false)));
        assert!(
            claude["versions"].as_array().unwrap().iter().any(|v| v["version"] == "9.9.9"),
            "the older version stays for switching back"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a failure shows is Janus's own wording: the job's reason and the log lines the popover
    /// shows name neither the install tool, nor the package, nor `node_modules`. The raw log keeps
    /// the command line for `查看日志`.
    #[test]
    fn a_failed_install_keeps_internal_names_out_of_the_reason() {
        let dir = janus_base::testkit::scratch::dir("runtime-safe-reason");
        let app = crate::testkit::agents(&dir);
        // The test app runs `python3` as the runtime, and its version check refuses it.
        app.start_runtime_install(Claude, Some("10.0.0".into())).unwrap();
        app.runtime_state.wait_idle(Claude);
        let claude = dressed(&app, "claude");
        let job = &claude["job"];
        assert_eq!(job["state"], "error");
        assert_eq!(claude["line"]["problem"]["title"], "Node 版本太旧了", "Janus's own Node check, taken as it is");
        let detail = job["detail"].as_str().unwrap();
        for bad in ["npm", "@agentclientprotocol", "node_modules"] {
            assert!(!detail.to_lowercase().contains(bad), "`{bad}` shown in the reason: {detail}");
        }
        let log = std::fs::read_to_string(app.k.cfg.layout.runtime_log("claude")).unwrap();
        let notes: Vec<&str> = log.lines().filter(|l| l.starts_with("== ")).collect();
        assert!(notes.iter().any(|l| l.contains("开始安装 10.0.0")), "the step is in the log: {notes:?}");
        assert!(!notes.iter().any(|l| l.to_lowercase().contains("npm") || l.contains("@agentclientprotocol")));
        assert_eq!(listed(&app, "claude")["current"], "9.9.9", "the working version stays current");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Pi's runtime runs only in the versions this Janus fixed: a session starts from that
    /// version directory, with Janus's launcher in place of `pi`, and from no other; the person
    /// cannot switch it, and one an older Janus installed reads as due for an update.
    #[test]
    fn a_fixed_runtime_starts_only_from_its_own_version() {
        let dir = janus_base::testkit::scratch::dir("runtime-fixed");
        let app = crate::testkit::agents(&dir);
        let fixed = Pi.profile().runtime.fixed().unwrap();
        let (entry, _pin) = app.runtime_entry(Pi).unwrap();
        let version = app.runtimes_dir().join("pi").join(fixed.version).real_path().unwrap();
        let env: HashMap<String, String> = app.runtime_env(Pi, &entry).into_iter().collect();
        assert_eq!(env["PI_ACP_PI_COMMAND"], version.join(script("janus-pi")).written());
        assert_eq!(env["JANUS_NODE"], app.k.cfg.node);
        assert!(app.runtime_env(Claude, &app.runtime_entry(Claude).unwrap().0).is_empty());
        let pi = listed(&app, "pi");
        assert_eq!((pi["fixed"].as_bool(), pi["updateAvailable"].as_bool()), (Some(true), Some(false)));

        // A version an older Janus installed: not started, offered as the update to this one's.
        let old = app.runtimes_dir().join("pi").join("0.0.1");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(".janus-runtime.json"), "{}").unwrap();
        switch_current(&app.runtimes_dir().join("pi"), "0.0.1").unwrap();
        assert!(app.runtime_entry(Pi).unwrap_err().to_string().contains("还没有安装"));
        let pi = listed(&app, "pi");
        assert_eq!((pi["latest"].as_str(), pi["updateAvailable"].as_bool()), (Some(fixed.version), Some(true)));
        let err = app.use_runtime_version(Pi, fixed.version).unwrap_err().to_string();
        assert!(err.contains("由 Janus 锁定"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The files the fixed runtime takes from what is built into Janus go into the version
    /// directory as they are, the launcher runnable. (What they say is `janus-assets`'s to test.)
    #[test]
    fn a_fixed_runtime_gets_janus_files() {
        let dir = janus_base::testkit::scratch::dir("runtime-files");
        let assets = Assets {
            pi: &[("janus-pi", "#!/bin/sh\n", true), ("janus-pi.mjs", "launch", false)],
            ..Default::default()
        };
        write_fixed_files(Pi.profile().runtime.fixed().unwrap(), &assets, &dir).unwrap();
        // Windows has no such mark: what runs there is told by its name.
        if Os::HERE == Os::Macos {
            let runs = |f: &str| janus_base::sys::is_executable(&std::fs::metadata(dir.join(f)).unwrap());
            assert!(runs("janus-pi"), "pi-acp runs it as a command");
            assert!(!runs("janus-pi.mjs"));
        }
        assert_eq!(std::fs::read_to_string(dir.join("janus-pi.mjs")).unwrap(), "launch");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The agent's own program comes from the package npm installs for this machine, named as npm
    /// names platforms (`darwin`, not Rust's `macos`).
    #[test]
    fn a_program_comes_from_the_package_for_this_platform() {
        let dir = janus_base::testkit::scratch::dir("runtime-program");
        let d = Opencode.profile().runtime;
        assert!(entry_in(d, &dir).is_err(), "nothing installed yet");
        let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x64" };
        let (package, name) = match Os::HERE {
            Os::Macos => ("cli-darwin", "bin/opencode"),
            Os::Windows => ("cli-windows", "bin/opencode.exe"),
        };
        let program = dir.join("node_modules/@opencode").join(format!("{package}-{arch}")).join(name);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        assert_eq!(entry_in(d, &dir).unwrap(), program);
        let (run, args) = d.command(&program, "node", d.acp_args());
        assert_eq!((run, args), (program.written(), vec!["acp".to_string()]), "run as it is");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_comes_from_the_package_bin() {
        let dir = janus_base::testkit::scratch::dir("runtime-entry");
        let d = Claude.profile().runtime;
        let pkg = dir.join("node_modules").join(d.package().unwrap());
        std::fs::create_dir_all(pkg.join("dist")).unwrap();
        std::fs::write(
            pkg.join("package.json"),
            r#"{ "bin": { "claude-agent-acp": "./dist/index.js" }, "main": "dist/lib.js" }"#,
        )
        .unwrap();
        std::fs::write(pkg.join("dist/index.js"), "").unwrap();
        assert_eq!(entry_in(d, &dir).unwrap(), pkg.join("dist/index.js"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
