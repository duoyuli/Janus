//! The person's own environment, in every agent's and MCP server's HOME. Each works in a HOME of
//! its own (`Layout::agent_sandbox`, `Layout::server_sandbox`) that mirrors the person's: every
//! entry of their home folder is linked there at the same place, so sign-ins (the macOS keychain,
//! GitHub CLI, Lark CLI …), toolchains and settings work as in their terminal, and what a tool
//! refreshes is written back to theirs. What stays out: the paths in one list the person edits in
//! the settings, which starts as the agents' setup (instructions, skills and MCP come from Janus
//! alone); Janus's own data, always; and, in the HOME of each kind of agent, what that kind would
//! write to or load of the person's by itself (`Profile::never_linked`).

use crate::kinds::AgentKind;
use crate::{Agent, Agents};
use anyhow::{Context, Result, bail};
use janus_base::config::DEFAULT_HOME;
use janus_base::layout::Sandbox;
use janus_base::paths::{Written, is_under, said_on};
use janus_base::process::StartAsync;
use janus_base::sys::{NAMED_FILES, Os, RealPath, file_number, is_systems_own, leads_to, remove_link};
use janus_base::turn::Turns;
use janus_base::util::now_ms;
use janus_store::ConfigKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// The id of the one row that holds the person's `Changes`; there is none while they changed nothing.
const ID: &str = "hidden";

janus_base::wire_enum! {
    /// Why a path is on the list.
    pub enum Why {
        /// Hidden by default: where an agent keeps its instructions, skills, MCP and sign-in.
        Agent = "agent",
        /// The person added it.
        Custom = "custom",
    }
}

/// The paths hidden by default, whether or not they are on this computer: where each kind of agent
/// Janus runs here keeps its setup.
pub fn default_hidden() -> Vec<&'static str> {
    default_hidden_on(Os::HERE)
}

fn default_hidden_on(os: Os) -> Vec<&'static str> {
    let here = AgentKind::ALL.iter().map(|k| k.profile()).filter(|p| p.runtime.runs_on(os));
    let paths: BTreeSet<&str> = here.flat_map(|p| p.host_paths).copied().collect();
    paths.into_iter().collect()
}

/// How the person changed the default list, as stored: what they added and which defaults they took
/// out. A default they never saw is in neither, so it applies to them too.
#[derive(Default, Serialize, Deserialize)]
struct Changes {
    added: Vec<String>,
    removed: Vec<String>,
}

impl Changes {
    /// Every path hidden, one inside another included.
    fn all(&self) -> Vec<String> {
        let defaults = default_hidden();
        let kept = defaults.iter().map(|p| p.to_string()).filter(|p| !self.removed.contains(p));
        let added = self.added.iter().filter(|a| !defaults.iter().any(|p| p == a) || self.removed.contains(a));
        kept.chain(added.cloned()).collect()
    }

    /// The list as the person reads and changes it: a path inside another hidden one is left out,
    /// it is hidden with it.
    fn shown(&self) -> Vec<String> {
        let all = self.all();
        all.iter().filter(|p| !all.iter().any(|o| o != *p && within(p, o))).cloned().collect()
    }

    /// The changes that make the shown list `wanted`. What was not shown is as it was; a default
    /// that is now inside a wanted path was not taken out.
    fn to(&self, wanted: &[String]) -> Changes {
        let (defaults, shown) = (default_hidden(), self.shown());
        let is_default = |p: &String| defaults.iter().any(|d| d == p);
        let unseen = self.added.iter().filter(|a| !shown.contains(a));
        let added: Vec<String> = wanted.iter().filter(|w| !is_default(w)).chain(unseen).cloned().collect();
        let gone = shown.iter().filter(|p| is_default(p) && !wanted.iter().any(|w| within(p, w)));
        let removed = self.removed.iter().filter(|r| !wanted.contains(r)).chain(gone).cloned().collect();
        Changes { added, removed }
    }

    fn none(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

/// Folders whose entries are mirrored one by one rather than linked whole: a sandbox's folders for
/// settings (`sys::settings_env`) live in them, and they hold other agents' and tools' settings side by side.
const SPLIT: &[&str] = &[
    ".cache",
    ".config",
    ".local",
    ".local/share",
    ".local/state",
    "AppData",
    "AppData/Local",
    "AppData/Roaming",
    "Library",
    "Library/Application Support",
];

/// What is never linked: the Trash, which macOS keeps from other processes anyway.
const SKIP: &[&str] = &[".Trash"];

/// A path in the home folder, as stored: relative, with `/` between its parts. `~/` in front is
/// taken off; an absolute path or one that climbs out (`..`) is refused.
pub fn normalize(path: &str) -> Result<String> {
    let p = path.trim();
    let p = janus_base::paths::read(p);
    let p = p.strip_prefix("~/").unwrap_or(&p).trim_end_matches('/');
    if p.is_empty() || p == "~" {
        bail!("请填写用户目录下的一个路径，例如 .aws");
    }
    let mut parts = vec![];
    for c in Path::new(p).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => match Os::HERE {
                Os::Macos => bail!("{path} 不是用户目录下的路径：只能填 ~/ 之后的部分，不能用 .."),
                Os::Windows => bail!("{path} 不是用户目录下的路径：只能填用户目录里的，不能用 .."),
            },
        }
    }
    if parts.is_empty() {
        bail!("请填写用户目录下的一个路径，例如 .aws");
    }
    Ok(parts.join("/"))
}

fn within(path: &str, folder: &str) -> bool {
    path == folder || path.starts_with(&format!("{folder}/"))
}

/// Whether something is at `path` (a link counts, even a broken one).
fn present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// What stays out of a mirror: the hidden paths and what is in them.
#[derive(Default)]
pub struct Rules {
    hidden: Vec<String>,
}

impl Rules {
    /// Whether path `rel` of the home folder is kept from the agent.
    pub fn hidden(&self, rel: &str) -> bool {
        SKIP.contains(&rel) || self.hidden.iter().any(|h| within(rel, h))
    }

    /// A folder mirrored entry by entry: a wide one, or one with something hidden inside.
    fn split(&self, rel: &str) -> bool {
        SPLIT.contains(&rel) || self.hidden.iter().any(|h| h != rel && within(h, rel))
    }
}

/// The name a sandbox's own file or folder is kept under while the person's is linked there.
fn aside(at: &Path) -> PathBuf {
    beside(at, ".janus-own")
}

/// The name of the file a tool put in the place of a link, the latest: the person's is linked there again.
fn apart(at: &Path) -> PathBuf {
    beside(at, ".janus-apart")
}

fn beside(at: &Path, ending: &str) -> PathBuf {
    let mut name = at.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    at.with_file_name(name)
}

/// The files linked into a sandbox as a second name of the person's (`sys::link`, where Windows lets an account
/// make no other), each with the number of the file it was (`sys::file_number`). Such a link looks like a
/// file of the sandbox's own once either side is replaced, so which were links is on record.
/// Kept in the sandbox's HOME; on macOS there are none, and no file.
type SecondNames = BTreeMap<String, i64>;

const SECOND_NAMES: &str = ".janus-links.json";

/// Clear away the links on record that no longer lead to the person's file, before the home is mirrored
/// again: each would go on giving what the file held, also once the person hides or deletes it. One the
/// person's side replaced is only an old name of theirs, and goes; what a tool in the sandbox put in its
/// place is kept (`apart`).
fn clear_broken(sandbox: &Path, home: &Path, was: &SecondNames) -> Result<()> {
    let root = sandbox.real_path()?;
    for (rel, number) in was {
        let at = sandbox.join(rel);
        // In the sandbox itself, not through a link to a folder of the person's.
        let own_place = at.parent().and_then(|p| p.real_path().ok()).is_some_and(|p| p.starts_with(&root));
        if !own_place || leads_to(&at, &home.join(rel)) || !at.is_file() || at.is_symlink() {
            continue;
        }
        if file_number(&at)? == *number {
            janus_base::sys::remove_file(&at)?;
        } else {
            janus_base::sys::rename(&at, apart(&at))?;
        }
        let kept = aside(&at);
        if present(&kept) {
            janus_base::sys::rename(&kept, &at)?;
        }
    }
    Ok(())
}

/// Link `rel` of `home` into `sandbox` at the same place. What the sandbox had there itself is
/// kept aside (`aside`) and comes back when the path is hidden.
fn link(sandbox: &Path, home: &Path, rel: &str, make: MakeLink) -> Result<()> {
    let (at, target) = (sandbox.join(rel), home.join(rel));
    if leads_to(&at, &target) {
        return Ok(());
    }
    match std::fs::symlink_metadata(&at) {
        Ok(m) if m.file_type().is_symlink() => remove_link(&at)?,
        // A folder mirrored entry by entry before (something in it was hidden) holds only links
        // Janus made: it goes, the whole folder is linked now.
        Ok(m) if m.is_dir() && only_ours(&at, &target) => {
            for e in std::fs::read_dir(&at)?.flatten() {
                remove_link(&e.path())?;
            }
            std::fs::remove_dir(&at)?;
        }
        Ok(m) => {
            let kept = aside(&at);
            // The sandbox's own is there already, so a file here was put over the link since.
            let to = if present(&kept) && m.is_file() { apart(&at) } else { kept };
            if m.is_dir() && present(&to) {
                bail!("{} 已有自己的 {rel}，也已经存过一份，没有链接", sandbox.display());
            }
            janus_base::sys::rename(&at, &to)?;
        }
        Err(_) => {}
    }
    make(&target, &at)?;
    Ok(())
}

/// How a link is made: `sys::link`, but for a test of the one that makes a second name.
type MakeLink = fn(&Path, &Path) -> std::io::Result<()>;

/// Whether folder `at` holds nothing but links Janus made to what is in `target`.
fn only_ours(at: &Path, target: &Path) -> bool {
    std::fs::read_dir(at)
        .is_ok_and(|entries| entries.flatten().all(|e| leads_to(&e.path(), &target.join(e.file_name()))))
}

/// Take back the link `link` made, and put back what the sandbox kept aside. Anything else at
/// `rel` (the sandbox's own) is left alone; the person's own files are never touched.
fn unlink(sandbox: &Path, home: &Path, rel: &str) -> Result<()> {
    let at = sandbox.join(rel);
    if leads_to(&at, &home.join(rel)) {
        remove_link(&at)?;
        let kept = aside(&at);
        if present(&kept) {
            janus_base::sys::rename(&kept, &at)?;
        }
    }
    Ok(())
}

/// A real folder at `rel` in the sandbox, to mirror into: a link Janus made there goes, a file the
/// sandbox had is kept aside.
fn real_dir(sandbox: &Path, home: &Path, rel: &str) -> Result<()> {
    let at = sandbox.join(rel);
    match std::fs::symlink_metadata(&at) {
        Ok(m) if m.is_dir() => return Ok(()),
        Ok(_) if leads_to(&at, &home.join(rel)) => remove_link(&at)?,
        Ok(_) => janus_base::sys::rename(&at, aside(&at))?,
        Err(_) => {}
    }
    std::fs::create_dir_all(&at)?;
    Ok(())
}

/// Make `sandbox` mirror `home` but what `rules` hide, in folder `dir`: each entry is linked, a
/// split folder is mirrored in turn, and links to what is now hidden or gone are taken back.
/// Problems with single entries are collected, not fatal: the rest is still mirrored.
fn mirror_dir(m: &mut Mirror, dir: &str) {
    let (sandbox, home) = (m.sandbox, m.home);
    let join = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    let mut seen = BTreeSet::new();
    for e in std::fs::read_dir(home.join(dir)).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if e.metadata().is_ok_and(|about| is_systems_own(&name, &about)) {
            continue;
        }
        let rel = join(&name);
        seen.insert(rel.clone());
        let done = if m.rules.hidden(&rel) || NAMED_FILES.iter().any(|(_, file)| *file == rel) {
            unlink(sandbox, home, &rel)
        } else if m.rules.split(&rel) && e.file_type().is_ok_and(|t| t.is_dir()) {
            real_dir(sandbox, home, &rel).map(|()| mirror_dir(m, &rel))
        } else {
            link(sandbox, home, &rel, m.make).map(|()| m.note_second_name(&rel))
        };
        if let Err(err) = done {
            m.problems.push(format!("~/{rel}：{err:#}"));
        }
    }
    for e in std::fs::read_dir(sandbox.join(dir)).into_iter().flatten().flatten() {
        let rel = join(&e.file_name().to_string_lossy());
        if !seen.contains(&rel)
            && let Err(err) = unlink(sandbox, home, &rel)
        {
            m.problems.push(format!("~/{rel}：{err:#}"));
        }
    }
}

/// One mirroring of a home folder into a sandbox.
struct Mirror<'a> {
    sandbox: &'a Path,
    home: &'a Path,
    rules: &'a Rules,
    make: MakeLink,
    /// The second names there are now.
    names: SecondNames,
    problems: Vec<String>,
}

impl Mirror<'_> {
    /// Put `rel`, linked just now or before, on record if it is a second name of a file.
    fn note_second_name(&mut self, rel: &str) {
        let at = self.sandbox.join(rel);
        if !at.is_symlink()
            && let Ok(number) = file_number(&at)
        {
            self.names.insert(rel.to_string(), number);
        }
    }
}

/// Make the sandbox HOME `sandbox` mirror `home`, but what `rules` hide; what went wrong.
fn mirror(sandbox: &Path, home: &Path, rules: &Rules, make: MakeLink) -> Vec<String> {
    let record = sandbox.join(SECOND_NAMES);
    let read = || -> Result<SecondNames> {
        std::fs::create_dir_all(sandbox)?;
        let was = if record.is_file() { serde_json::from_slice(&std::fs::read(&record)?)? } else { SecondNames::new() };
        clear_broken(sandbox, home, &was)?;
        Ok(was)
    };
    let (was, problems) = match read() {
        Ok(was) => (was, vec![]),
        Err(err) => (SecondNames::new(), vec![format!("{}：{err:#}", sandbox.display())]),
    };
    let mut m = Mirror { sandbox, home, rules, make, names: SecondNames::new(), problems };
    mirror_dir(&mut m, "");
    if m.names != was
        && let Err(err) = serde_json::to_vec(&m.names)
            .map_err(anyhow::Error::from)
            .and_then(|names| janus_base::util::write_whole(&record, &names))
    {
        m.problems.push(format!("{SECOND_NAMES}：{err:#}"));
    }
    m.problems
}

/// A command's exit code and output, cut to a readable length: run in `env`, else Janus's own, with `home` as the
/// home folder. Out of time, it is ended with what it started.
async fn run(command: &str, env: Option<&[(String, String)]>, home: &Path) -> Value {
    let mut cmd = tokio::process::Command::from(janus_base::sys::in_shell(command, home, env));
    cmd.current_dir(home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let failed = |err: std::io::Error| json!({ "code": null, "output": format!("运行失败：{err}") });
    let (child, family) = match cmd.start_family() {
        Ok(started) => started,
        Err(err) => return failed(err),
    };
    let ended = child.wait_with_output();
    tokio::pin!(ended);
    match tokio::time::timeout(TRY_FOR, &mut ended).await {
        Err(_) => {
            family.stop();
            json!({ "code": null, "output": format!("{} 秒没有结束，已停止", TRY_FOR.as_secs()) })
        }
        Ok(Err(err)) => failed(err),
        Ok(Ok(out)) => {
            family.let_go();
            let mut text = janus_base::sys::decoded(&out.stdout);
            text.push_str(&janus_base::sys::decoded(&out.stderr));
            let text: String = text.chars().take(4000).collect();
            json!({ "code": out.status.code(), "output": text })
        }
    }
}

/// How long a command tried from the settings may run.
const TRY_FOR: Duration = Duration::from_secs(20);

/// Held while a sandbox mirrors the person's home folder, so a launch and a change of the hidden
/// list do not move the same entries at once.
#[derive(Default)]
pub(crate) struct HostMirror(Turns);

impl Agents {
    /// How the person changed the default list.
    fn hidden_changes(&self) -> Result<Changes> {
        let stored = self.k.db.get_config(ConfigKind::HostEnv, ID)?;
        Ok(stored.map(serde_json::from_value).transpose().context("读取不带给 Agent 的路径失败")?.unwrap_or_default())
    }

    /// The paths kept out of a sandbox: the person's list, Janus's own data, and in the sandbox of
    /// an agent what its `kind` never gets linked.
    pub fn hidden_from(&self, kind: Option<AgentKind>) -> Result<Rules> {
        let mut hidden = self.hidden_changes()?.all();
        hidden.extend(self.janus_in_host());
        hidden.extend(kind.into_iter().flat_map(|k| k.profile().never_linked).map(|p| p.to_string()));
        Ok(Rules { hidden })
    }

    /// Whether `file`, where it is with every link followed, is something the person's list keeps from the
    /// agents; a path on the list that is a link keeps what it leads to, too.
    pub fn is_kept_from_agents(&self, file: &Path) -> Result<bool> {
        let host = &self.k.cfg.host_home;
        let host = host.real_path().unwrap_or_else(|_| host.clone());
        Ok(self
            .hidden_changes()?
            .all()
            .iter()
            .map(|rel| host.at(rel))
            .any(|listed| is_under(file, &listed) || listed.real_path().is_ok_and(|real| is_under(file, &real))))
    }

    /// Where Janus keeps its data in the home folder, never mirrored: the default place, and the
    /// home in use when it is elsewhere in the home folder (a sandbox lives in it, and would hold
    /// itself).
    fn janus_in_host(&self) -> Vec<String> {
        let home = self.k.cfg.layout.home();
        let home = home.real_path().unwrap_or_else(|_| home.to_path_buf());
        let host = self.k.cfg.host_home.real_path().unwrap_or_else(|_| self.k.cfg.host_home.clone());
        let used = home.name_from(&host).filter(|r| !r.is_empty());
        let elsewhere = used.filter(|u| !within(u, DEFAULT_HOME));
        [DEFAULT_HOME.to_string()].into_iter().chain(elsewhere).collect()
    }

    /// A path as the settings give it: under the home folder, or a full path in it (what the
    /// system's open panel picks), which is made relative to it.
    fn in_host_home(&self, path: &str) -> Result<String> {
        if !path.starts_with('/') && !Path::new(path).is_absolute() {
            return Ok(path.to_string());
        }
        let host = &self.k.cfg.host_home;
        let real = host.real_path().unwrap_or_else(|_| host.clone());
        let p = Path::new(path);
        match p.name_from(host).or_else(|| p.name_from(&real)) {
            Some(rel) if !rel.is_empty() => Ok(rel),
            _ => bail!("{path} 不在用户目录（{}）里，不能加", host.display()),
        }
    }

    /// Mirror the person's home into a sandbox about to be used, an agent's of `kind` or, with none,
    /// one that is no agent's (an MCP server's, the settings' try). Entries that cannot be linked are
    /// written to the log; the process starts without them. What is not linked but named
    /// (`sys::NAMED_FILES`) goes into `sandbox.named`.
    // @project-doc docs/operations/20261031-security.md#host_env
    pub fn link_host(&self, sandbox: &mut Sandbox, kind: Option<AgentKind>) -> Result<()> {
        let (rules, home) = (self.hidden_from(kind)?, &self.k.cfg.host_home);
        let _one = self.host_mirror.0.take();
        for p in mirror(&sandbox.home, home, &rules, |target, at| janus_base::sys::link(target, at)) {
            janus_base::config::log(format!("没能把 {p} 链接进 {}", sandbox.home.display()));
        }
        // One the person does not have is the sandbox's own to make.
        let named = NAMED_FILES.iter().filter(|(_, file)| !rules.hidden(file) && home.join(file).is_file());
        sandbox.named = named.map(|(var, file)| (var.to_string(), home.join(file).written())).collect();
        Ok(())
    }

    /// Path `rel` of the person's home folder, in words for them.
    fn said(&self, rel: &str) -> String {
        said_on(Os::HERE, &self.k.cfg.host_home, rel)
    }

    /// The settings page's view: the hidden list, each path as stored and as people write it here
    /// (`said`), with why it is on it (`Why`) and whether it is on this computer right now; Janus's own
    /// data, hidden always (`janus`, `janusSaid`); whether the list is still the defaults.
    pub fn host_env(&self) -> Result<Value> {
        let (changes, defaults) = (self.hidden_changes()?, default_hidden());
        let hidden: Vec<Value> = changes
            .shown()
            .iter()
            .map(|p| {
                let why = if defaults.iter().any(|d| d == p) { Why::Agent } else { Why::Custom };
                json!({ "path": p, "said": self.said(p), "why": why, "here": present(&self.k.cfg.host_home.join(p)) })
            })
            .collect();
        let janus = self.janus_in_host();
        let said: Vec<String> = janus.iter().map(|p| self.said(p)).collect();
        // By what it comes to: taking out what is no default here changes nothing.
        let as_new = changes.shown() == Changes::default().shown();
        Ok(json!({ "hidden": hidden, "janus": janus, "janusSaid": said, "defaults": as_new }))
    }

    /// Hide exactly `paths` from now on (`null` goes back to the defaults): each a path in the home
    /// folder, none the person added inside another. Every sandbox there is changes at once, so
    /// sessions already running see it too.
    pub fn save_host_env(&self, body: &Value) -> Result<Value> {
        let changes = if body["paths"].is_null() {
            Changes::default()
        } else {
            let mut wanted: Vec<String> = vec![];
            for p in body["paths"].as_array().into_iter().flatten() {
                let p = normalize(&self.in_host_home(p.as_str().unwrap_or(""))?)?;
                if self.janus_in_host().iter().any(|j| within(&p, j) || within(j, &p)) {
                    bail!("{} 是 Janus 的数据目录（或包含它），本来就不带给 Agent，不用再加", self.said(&p));
                }
                if !wanted.contains(&p) {
                    wanted.push(p);
                }
            }
            let defaults = default_hidden();
            for a in &wanted {
                let inside = |b: &&String| *b != a && within(b, a) && !defaults.iter().any(|d| d == b);
                if let Some(b) = wanted.iter().find(inside) {
                    let (inner, outer) = (self.said(b), self.said(a));
                    bail!("{inner} 在 {outer} 里面，加 {outer} 就够了");
                }
            }
            self.hidden_changes()?.to(&wanted)
        };
        if changes.none() {
            self.k.db.delete_config(ConfigKind::HostEnv, ID)?;
        } else {
            self.k.db.put_config(ConfigKind::HostEnv, ID, &serde_json::to_value(&changes)?, now_ms())?;
        }
        for agent in self.k.db.list::<Agent>()? {
            let mut sandbox = self.k.cfg.layout.agent_sandbox(&agent.id);
            // One that never ran has no HOME yet: its first start makes it.
            if sandbox.home.is_dir() {
                self.link_host(&mut sandbox, Some(agent.kind))?;
            }
        }
        for home in self.k.cfg.layout.server_homes() {
            self.link_host(&mut Sandbox::new(home, PathBuf::new()), None)?;
        }
        self.host_env()
    }

    /// Run `command` (`sys::in_shell`) twice: as this computer's user (Janus's environment, in the home
    /// folder) and as an agent would (a sandbox of its own, without what is on the list), and say how
    /// each went, so the person sees whether a tool works for agents.
    pub async fn try_host_command(&self, command: &str) -> Result<Value> {
        if command.trim().is_empty() {
            bail!("请填写要试的命令，例如 gh auth status");
        }
        let mut probe = self.k.cfg.layout.host_probe();
        self.link_host(&mut probe, None)?;
        let env = crate::sandbox::sandbox_vars(&probe)?;
        let (host, agent) =
            tokio::join!(run(command, None, &self.k.cfg.host_home), run(command, Some(&env), &probe.home));
        Ok(json!({ "host": host, "agent": agent }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(hidden: &[&str]) -> Rules {
        Rules { hidden: hidden.iter().map(|s| s.to_string()).collect() }
    }

    fn mirrored(sandbox: &Path, home: &Path, hidden: Vec<String>) -> Vec<String> {
        mirror(sandbox, home, &Rules { hidden }, |target, at| janus_base::sys::link(target, at))
    }

    #[test]
    fn paths_stay_inside_home() {
        assert_eq!(normalize("~/.aws/").unwrap(), ".aws");
        assert_eq!(normalize("./.config/gh").unwrap(), ".config/gh");
        for bad in ["", "~", "/etc/passwd", "../x", ".config/../.codex"] {
            assert!(normalize(bad).is_err(), "{bad}");
        }
        let r = rules(&[".codex", ".config/claude", "Library/Application Support/Claude"]);
        assert!(r.hidden(".codex") && r.hidden(".codex/auth.json") && r.hidden(".Trash"));
        assert!(!r.hidden(".codexx") && !r.hidden(".config"));
        assert!(r.split(".config") && r.split("Library") && r.split("Library/Application Support"));
        assert!(!r.split(".codex") && !r.split(".lark-cli"));
        assert!(
            rules(&[".ssh/id_rsa"]).split(".ssh"),
            "a folder with something hidden inside is mirrored entry by entry"
        );
    }

    /// Everything of the home folder reaches the sandbox but what is hidden: wide folders entry by
    /// entry, the rest linked whole; what the sandbox had itself is kept aside, and comes back when
    /// the person's is hidden; links to what is gone or hidden are taken back.
    #[test]
    fn a_sandbox_mirrors_home_but_what_is_hidden() {
        let dir = janus_base::testkit::scratch::dir("a_sandbox_mirrors_home_but_what_is_hidden");
        let (home, sandbox) = (dir.join("home"), dir.join("sandbox"));
        for d in [
            ".config/gh",
            ".config/claude",
            ".lark-cli",
            "Library/Keychains",
            "Library/Application Support/lark-cli",
            ".codex",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        std::fs::write(home.join(".config/gh/hosts.yml"), "github.com").unwrap();
        std::fs::write(home.join(".netrc"), "machine").unwrap();
        // The sandbox made its own before: a signed-out profile, and its XDG folder.
        std::fs::create_dir_all(sandbox.join(".lark-cli")).unwrap();
        std::fs::write(sandbox.join(".lark-cli/config.json"), "own").unwrap();
        std::fs::create_dir_all(sandbox.join(".config")).unwrap();

        let hidden = vec![".codex".to_string(), ".config/claude".to_string()];
        assert!(mirrored(&sandbox, &home, hidden.clone()).is_empty());
        assert_eq!(std::fs::read_to_string(sandbox.join(".config/gh/hosts.yml")).unwrap(), "github.com");
        assert!(
            std::fs::symlink_metadata(sandbox.join(".config")).unwrap().is_dir(),
            "a wide folder is mirrored entry by entry"
        );
        assert!(leads_to(&sandbox.join(".netrc"), &home.join(".netrc")));
        assert!(leads_to(&sandbox.join(KEYCHAIN), &home.join(KEYCHAIN)));
        assert!(leads_to(
            &sandbox.join("Library/Application Support/lark-cli"),
            &home.join("Library/Application Support/lark-cli")
        ));
        assert!(!present(&sandbox.join(".codex")) && !present(&sandbox.join(".config/claude")), "agents' own stay out");
        assert_eq!(std::fs::read_to_string(sandbox.join(".lark-cli.janus-own/config.json")).unwrap(), "own");
        assert!(mirrored(&sandbox, &home, hidden).is_empty(), "mirroring again changes nothing");

        // Hidden later: the link goes and the sandbox's own comes back; gone from home: link goes.
        std::fs::remove_file(home.join(".netrc")).unwrap();
        assert!(mirrored(&sandbox, &home, vec![".lark-cli".into(), ".config/gh/hosts.yml".into()]).is_empty());
        assert_eq!(std::fs::read_to_string(sandbox.join(".lark-cli/config.json")).unwrap(), "own");
        assert!(!present(&sandbox.join(".netrc")));
        assert!(
            std::fs::symlink_metadata(sandbox.join(".config/gh")).unwrap().is_dir(),
            "split to hide one file inside"
        );
        assert!(!present(&sandbox.join(".config/gh/hosts.yml")));
        assert!(leads_to(&sandbox.join(".codex"), &home.join(".codex")), "no longer hidden");
        assert!(home.join(".config/gh/hosts.yml").exists() && home.join(".lark-cli").exists(), "the person's own stay");
        // Shown again: the folder split for it is one link again.
        assert!(mirrored(&sandbox, &home, vec![]).is_empty());
        assert!(leads_to(&sandbox.join(".config/gh"), &home.join(".config/gh")));
    }

    const KEYCHAIN: &str = "Library/Keychains";

    /// The default list on a Mac, one by one: nothing more, nothing less.
    const ON_A_MAC: [&str; 8] =
        [".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".grok", ".pi"];
    /// On Windows: without Grok, which Janus does not run there. None of the others keeps its setup in `AppData`.
    const ON_WINDOWS: [&str; 7] =
        [".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".pi"];
    const DEFAULTS: &[&str] = match Os::HERE {
        Os::Macos => &ON_A_MAC,
        Os::Windows => &ON_WINDOWS,
    };

    /// An agent of `kind` as stored, and its sandbox.
    fn stored(app: &Agents, id: &str, kind: AgentKind) -> Sandbox {
        let agent = crate::testkit::test_agent(id, kind.as_str(), json!({}));
        app.k.db.put_config(ConfigKind::Agent, id, &agent, 0).unwrap();
        app.k.cfg.layout.agent_sandbox(id)
    }

    /// Every file under `dir`, links followed, with what it holds.
    fn holds(dir: &Path) -> Vec<(PathBuf, String)> {
        let inside = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
        inside
            .flat_map(|p| match p.is_dir() {
                true => holds(&p),
                false => vec![(p.clone(), String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string())],
            })
            .collect()
    }

    /// The setup of every agent the person has, in their own home folder, reaches no agent of Janus's by any
    /// path of its HOME, while the rest of the home does.
    #[test]
    fn no_agent_finds_the_persons_agent_setup() {
        let dir = janus_base::testkit::scratch::dir("no_agent_finds_the_persons_agent_setup");
        let app = crate::testkit::agents(&dir.join("janus"));
        let home = app.k.cfg.host_home.clone();
        let write = |rel: &str, text: &str| {
            std::fs::create_dir_all(home.join(rel).parent().unwrap()).unwrap();
            std::fs::write(home.join(rel), text).unwrap();
        };
        for rel in [
            ".codex/config.toml",
            ".codex/auth.json",
            ".codex/AGENTS.md",
            ".codex/skills/own/SKILL.md",
            ".claude/settings.json",
            ".claude/CLAUDE.md",
            ".claude/skills/own/SKILL.md",
            ".claude.json",
            ".agents/skills/own/SKILL.md",
            ".config/opencode/opencode.json",
            ".gemini/settings.json",
            ".pi/agent/settings.json",
        ] {
            write(rel, "KEPT-FROM-AGENTS");
        }
        if DEFAULTS.contains(&".grok") {
            write(".grok/config.toml", "KEPT-FROM-AGENTS");
        }
        write(".aws/credentials", "FOR-TOOLS");
        write(".config/gh/hosts.yml", "FOR-TOOLS");
        write("AppData/Roaming/GitHub CLI/hosts.yml", "FOR-TOOLS");
        for kind in AgentKind::ALL.iter().copied() {
            let sandbox = stored(&app, kind.as_str(), kind);
            // Twice: what an earlier start linked is no way in either.
            for _ in 0..2 {
                app.sandbox_env(kind.as_str(), kind).unwrap();
                let found = holds(&sandbox.home);
                let kept: Vec<_> = found.iter().filter(|(_, text)| text.contains("KEPT-FROM-AGENTS")).collect();
                assert!(kept.is_empty(), "{kind:?} finds {kept:?}");
                assert_eq!(found.iter().filter(|(_, text)| text == "FOR-TOOLS").count(), 3, "{kind:?}: {found:?}");
            }
        }
    }

    /// git run as an agent has the person's settings, and writes new ones to their file; with the file
    /// hidden it has none.
    #[test]
    fn git_has_the_persons_settings_in_a_sandbox() {
        let dir = janus_base::testkit::scratch::dir("git_has_the_persons_settings_in_a_sandbox");
        let app = crate::testkit::agents(&dir.join("janus"));
        let file = app.k.cfg.host_home.join(".gitconfig");
        std::fs::create_dir_all(&app.k.cfg.host_home).unwrap();
        std::fs::write(&file, "[user]\n\tname = Somebody\n").unwrap();
        stored(&app, "a1", AgentKind::Codex);
        let git = |args: &[&str]| {
            let env = app.sandbox_env("a1", AgentKind::Codex).unwrap();
            let mut cmd = std::process::Command::new("git");
            cmd.args(["config", "--global"]).args(args).current_dir(&dir).env_clear().envs(env);
            let out = janus_base::process::Start::start_output(&mut cmd).unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(git(&["user.name"]), "Somebody");
        for name in ["one", "two"] {
            git(&["janus.test", name]);
            assert!(std::fs::read_to_string(&file).unwrap().contains(&format!("test = {name}")), "{name}");
            assert_eq!(git(&["janus.test"]), name);
        }
        app.save_host_env(&json!({ "paths": [".gitconfig"] })).unwrap();
        assert_eq!(git(&["user.name"]), "", "hidden");
        assert!(std::fs::read_to_string(&file).unwrap().contains("Somebody"), "their own stays");
    }

    /// Deleting an agent, or an MCP server's HOME, takes the links and leaves what they lead to.
    #[test]
    fn deleting_a_sandbox_leaves_the_persons_files() {
        let dir = janus_base::testkit::scratch::dir("deleting_a_sandbox_leaves_the_persons_files");
        let app = std::sync::Arc::new(crate::testkit::agents(&dir.join("janus")));
        let home = app.k.cfg.host_home.clone();
        let theirs =
            [".ssh/config", ".config/gh/hosts.yml", "AppData/Roaming/tool/settings", "work/notes.txt", ".netrc"];
        for rel in theirs {
            std::fs::create_dir_all(home.join(rel).parent().unwrap()).unwrap();
            std::fs::write(home.join(rel), "theirs").unwrap();
        }
        let agent = stored(&app, "a1", AgentKind::Codex);
        app.sandbox_env("a1", AgentKind::Codex).unwrap();
        let mut server = app.k.cfg.layout.server_sandbox("m1");
        app.link_host(&mut server, None).unwrap();
        for sandbox in [&agent, &server] {
            for rel in theirs {
                assert_eq!(std::fs::read_to_string(sandbox.home.join(rel)).unwrap(), "theirs", "{rel}");
            }
        }
        app.remove_agent("a1").unwrap();
        janus_base::layout::remove(&server.home);
        assert!(!present(&agent.home) && !present(&server.home));
        for rel in theirs {
            assert_eq!(std::fs::read_to_string(home.join(rel)).unwrap(), "theirs", "{rel}");
        }
    }

    /// Where an account may make no link to a file, the file gets a second name, which stops being one when
    /// either side is replaced. The next mirroring makes it one again, keeps what a tool in the sandbox
    /// wrote, and never leaves the person's old file there.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_broken_second_name_is_made_again() {
        let dir = janus_base::testkit::scratch::dir("a_broken_second_name_is_made_again");
        let (home, sandbox) = (dir.join("home"), dir.join("sandbox"));
        std::fs::create_dir_all(home.join("tools")).unwrap();
        let (theirs, here) = (home.join(".netrc"), sandbox.join(".netrc"));
        let mirrored = |hidden: &[&str]| {
            let problems = mirror(&sandbox, &home, &rules(hidden), |target, at| match target.is_dir() {
                true => janus_base::sys::link(target, at),
                false => std::fs::hard_link(target, at),
            });
            assert!(problems.is_empty(), "{problems:?}");
        };
        let replace = |file: &Path, text: &str| {
            let new = file.with_extension("new");
            std::fs::write(&new, text).unwrap();
            std::fs::rename(&new, file).unwrap();
        };
        let read = |file: &Path| std::fs::read_to_string(file).unwrap();
        std::fs::write(&theirs, "1").unwrap();
        mirrored(&[]);
        assert!(leads_to(&here, &theirs) && !here.is_symlink());

        replace(&theirs, "2");
        assert_eq!(read(&here), "1", "a second name of the file that was");
        mirrored(&[]);
        assert_eq!((read(&here), present(&apart(&here))), ("2".into(), false));

        for text in ["3", "4"] {
            replace(&here, text);
            mirrored(&[]);
            assert_eq!((read(&here), read(&apart(&here))), ("2".into(), text.into()));
        }

        replace(&theirs, "5");
        mirrored(&[".netrc"]);
        assert!(!present(&here), "hidden, and the file that was is no way around it");
        mirrored(&[]);
        replace(&theirs, "6");
        std::fs::remove_file(&theirs).unwrap();
        mirrored(&[]);
        assert!(!present(&here), "deleted by the person");
        assert!(home.join("tools").is_dir());
    }

    /// The list starts as the defaults, is saved whole, changes every sandbox at once and launches
    /// mirror it; Janus home is always hidden; one path inside another is refused.
    #[test]
    fn the_hidden_list_starts_as_the_defaults_and_applies_everywhere() {
        let dir = janus_base::testkit::scratch::dir("the_hidden_list_starts_as_the_defaults_and_applies_everywhere");
        let app = crate::testkit::agents(&dir.join("janus"));
        let home = app.k.cfg.host_home.clone();
        for p in [".codex", ".aws", ".config/gh", KEYCHAIN] {
            std::fs::create_dir_all(home.join(p)).unwrap();
        }
        let v = app.host_env().unwrap();
        assert_eq!(v["defaults"], true);
        let codex = v["hidden"].as_array().unwrap().iter().find(|h| h["path"] == ".codex").unwrap();
        assert_eq!((codex["why"].as_str(), codex["here"].as_bool()), (Some("agent"), Some(true)));

        let mut agent = stored(&app, "a1", AgentKind::Codex);
        app.link_host(&mut agent, Some(AgentKind::Codex)).unwrap();
        let mut server = app.k.cfg.layout.server_sandbox("m1");
        app.link_host(&mut server, None).unwrap();
        for at in [&agent.home, &server.home] {
            assert!(leads_to(&at.join(".config/gh"), &home.join(".config/gh")));
            assert!(leads_to(&at.join(".aws"), &home.join(".aws")), "credentials are not hidden by default");
            assert!(!present(&at.join(".codex")));
        }

        let v = app.save_host_env(&json!({ "paths": [".codex", "~/.config/gh", ".aws", "notes"] })).unwrap();
        assert_eq!(v["defaults"], false);
        let list: Vec<_> =
            v["hidden"].as_array().unwrap().iter().map(|h| (h["path"].as_str(), h["why"].as_str())).collect();
        let of = |path, why| (Some(path), Some(why));
        assert_eq!(
            list,
            [of(".codex", "agent"), of(".config/gh", "custom"), of(".aws", "custom"), of("notes", "custom")]
        );
        for at in [&agent.home, &server.home] {
            assert!(!present(&at.join(".config/gh")) && !present(&at.join(".aws")), "hidden at once in every sandbox");
        }
        app.save_host_env(&json!({ "paths": [] })).unwrap();
        for at in [&agent.home, &server.home] {
            assert!(
                leads_to(&at.join(".aws"), &home.join(".aws")) && leads_to(&at.join(".codex"), &home.join(".codex"))
            );
        }

        // A full path in the home folder, as the open panel picks it, is made relative.
        let full = home.join(".aws").written();
        let v = app.save_host_env(&json!({ "paths": [full] })).unwrap();
        assert_eq!(v["hidden"][0]["path"], ".aws");
        for (bad, why) in [
            (json!([".config", ".config/gh"]), format!("在 {} 里面", app.said(".config"))),
            (json!(["../x"]), "不是用户目录下的路径".into()),
            (json!(["/etc"]), "不在用户目录".into()),
        ] {
            let err = app.save_host_env(&json!({ "paths": bad })).unwrap_err().to_string();
            assert!(err.contains(&why), "{bad}: {err}");
            assert!(Os::HERE == Os::Macos || !err.contains("~/"), "{err}");
        }
        app.save_host_env(&json!({ "paths": null })).unwrap();
        assert_eq!(app.host_env().unwrap()["defaults"], true, "null goes back to the defaults");
    }

    /// Each path is said as people write it here: from the disk on Windows, from `~` on a Mac.
    #[test]
    fn paths_are_said_as_people_write_them_here() {
        let home = Path::new("/Users/name");
        assert_eq!(said_on(Os::Macos, home, ".config/opencode"), "~/.config/opencode");
        let dir = janus_base::testkit::scratch::dir("paths_are_said_as_people_write_them_here");
        let app = crate::testkit::agents(&dir.join("janus"));
        let v = app.save_host_env(&json!({ "paths": [".config/gh"] })).unwrap();
        let at = |rel: &str| match Os::HERE {
            Os::Macos => format!("~/{rel}"),
            Os::Windows => format!(r"{}\{}", app.k.cfg.host_home.display(), rel.replace('/', r"\")),
        };
        assert_eq!(
            (v["hidden"][0]["path"].as_str(), v["hidden"][0]["said"].as_str()),
            (Some(".config/gh"), Some(&*at(".config/gh")))
        );
        assert_eq!((&v["janus"][0], &v["janusSaid"][0]), (&json!(".janus"), &json!(at(".janus"))));
    }

    /// A folder of `AppData` taken out leaves the ones beside it, in `Roaming` and in `Local`: where
    /// command-line tools keep their sign-ins on Windows.
    #[test]
    fn a_folder_of_appdata_is_hidden_alone() {
        let dir = janus_base::testkit::scratch::dir("a_folder_of_appdata_is_hidden_alone");
        let app = crate::testkit::agents(&dir.join("janus"));
        let home = app.k.cfg.host_home.clone();
        let (gone, stays) = (
            ["AppData/Roaming/GitHub CLI", "AppData/Local/tool/inner"],
            ["AppData/Roaming/gcloud", "AppData/Local/other", "AppData/Local/tool/beside", "AppData/LocalLow"],
        );
        for p in gone.iter().chain(&stays) {
            std::fs::create_dir_all(home.join(p)).unwrap();
        }
        let mut agent = stored(&app, "a1", AgentKind::Codex);
        app.link_host(&mut agent, Some(AgentKind::Codex)).unwrap();
        for p in gone.iter().chain(&stays) {
            assert!(reaches(&agent.home.join(p), &home.join(p)), "{p} is linked by default");
        }
        app.save_host_env(&json!({ "paths": gone.map(|p| home.at(p).written()) })).unwrap();
        for p in gone {
            assert!(!present(&agent.home.join(p)), "{p}");
        }
        for p in stays {
            assert!(reaches(&agent.home.join(p), &home.join(p)), "{p}");
        }
    }

    fn paths(v: &Value) -> Vec<&str> {
        v["hidden"].as_array().unwrap().iter().map(|h| h["path"].as_str().unwrap()).collect()
    }

    /// The defaults are exactly these paths, on each system. What each kind of agent never gets linked is named here
    /// one by one, so that none goes missing: a new kind has to be added to this list too.
    #[test]
    fn these_paths_are_hidden_by_default_and_each_kind_never_gets_its_own() {
        let never = |kind: AgentKind| -> &[&str] {
            match kind {
                AgentKind::Codex => &[".config/codex"],
                AgentKind::Claude => &[
                    ".claude.json.backup",
                    ".config/claude",
                    "Library/Caches/claude-cli-nodejs",
                    "Library/Application Support/Claude",
                    "AppData/Local/claude-cli-nodejs",
                    "AppData/Roaming/Claude",
                ],
                AgentKind::Pi | AgentKind::Antigravity => &[],
                AgentKind::Opencode => {
                    &[".local/share/opencode", ".local/state/opencode", ".cache/opencode", ".opencode"]
                }
                AgentKind::Grok => &[".config/grove", ".local/share/grove", ".cursor"],
            }
        };
        assert_eq!(default_hidden_on(Os::Macos), ON_A_MAC);
        assert_eq!(default_hidden_on(Os::Windows), ON_WINDOWS);
        for kind in AgentKind::ALL.iter().copied() {
            assert_eq!(kind.profile().never_linked, never(kind), "{kind:?}");
            for p in never(kind) {
                assert_eq!(normalize(p).unwrap(), *p);
                assert!(!ON_A_MAC.iter().any(|d| within(p, d)), "{kind:?}: ~/{p} is on the list already");
            }
        }
        for p in ON_A_MAC {
            assert_eq!(normalize(p).unwrap(), p);
            assert!(!ON_A_MAC.iter().any(|o| *o != p && within(p, o)), "{p} is on the list once");
        }
        // In the home folder itself, not in `.claude`.
        assert!(!within(".claude.json", ".claude"));
    }

    /// An agent never gets the person's own data of its kind, whatever the list says: it writes to
    /// its own. An agent of another kind, and an MCP server, gets it like the rest of the home.
    #[test]
    fn an_agent_never_writes_to_the_persons_data_of_its_kind() {
        let dir = janus_base::testkit::scratch::dir("an_agent_never_writes_to_the_persons_data_of_its_kind");
        let app = crate::testkit::agents(&dir.join("janus"));
        let home = app.k.cfg.host_home.clone();
        let all: BTreeSet<&str> = AgentKind::ALL.iter().flat_map(|k| k.profile().never_linked).copied().collect();
        for p in &all {
            std::fs::create_dir_all(home.join(p)).unwrap();
            std::fs::write(home.join(p).join("data"), "theirs").unwrap();
        }
        let mut server = app.k.cfg.layout.server_sandbox("m1");
        app.link_host(&mut server, None).unwrap();
        // Once as the list is by default, once with nothing on it, which every sandbox follows.
        for list in [Value::Null, json!([])] {
            app.save_host_env(&json!({ "paths": list })).unwrap();
            for kind in AgentKind::ALL.iter().copied() {
                let sandbox = stored(&app, kind.as_str(), kind);
                app.sandbox_env(kind.as_str(), kind).unwrap();
                for p in &all {
                    let own = kind.profile().never_linked.contains(p);
                    assert_eq!(reaches(&sandbox.home.join(p), &home.join(p)), !own, "{kind:?}: ~/{p} with {list}");
                }
                for p in kind.profile().never_linked {
                    std::fs::create_dir_all(sandbox.home.join(p)).unwrap();
                    std::fs::write(sandbox.home.join(p).join("data"), "own").unwrap();
                }
            }
            for p in &all {
                assert!(reaches(&server.home.join(p), &home.join(p)), "an MCP server: ~/{p}");
                assert_eq!(std::fs::read_to_string(home.join(p).join("data")).unwrap(), "theirs", "~/{p}");
            }
        }
        // A change of the list goes by the kind of each agent too.
        app.save_host_env(&json!({ "paths": ["notes"] })).unwrap();
        for kind in AgentKind::ALL {
            let sandbox = app.k.cfg.layout.agent_sandbox(kind.as_str());
            for p in kind.profile().never_linked {
                assert_eq!(std::fs::read_to_string(sandbox.home.join(p).join("data")).unwrap(), "own", "{kind:?}: {p}");
            }
        }
    }

    /// Whether `at` is the same file or folder as `target`, linked itself or through a folder above.
    fn reaches(at: &Path, target: &Path) -> bool {
        at.real_path().is_ok_and(|a| a == target.real_path().unwrap())
    }

    /// Someone who changed the list still gets the defaults they never saw, what they took out
    /// stays out, and only `null` brings it back, to the defaults.
    #[test]
    fn a_changed_list_follows_the_defaults() {
        let dir = janus_base::testkit::scratch::dir("a_changed_list_follows_the_defaults");
        let app = crate::testkit::agents(&dir);
        assert_eq!(paths(&app.host_env().unwrap()), DEFAULTS);
        // As if every other default had come since.
        app.k.db.put_config(ConfigKind::HostEnv, ID, &json!({ "added": ["notes"], "removed": [".pi"] }), 0).unwrap();
        let v = app.host_env().unwrap();
        let but =
            |out: &[&str]| DEFAULTS.iter().copied().filter(|p| !out.contains(p)).chain(["notes"]).collect::<Vec<_>>();
        assert_eq!(paths(&v), but(&[".pi"]));
        assert_eq!(v["defaults"], false);
        // Another change does not bring it back; adding it does.
        let mut next: Vec<&str> = paths(&v).into_iter().filter(|p| *p != ".gemini").collect();
        let v = app.save_host_env(&json!({ "paths": next })).unwrap();
        assert_eq!(paths(&v), but(&[".pi", ".gemini"]));
        next.push(".pi");
        let v = app.save_host_env(&json!({ "paths": next })).unwrap();
        assert!(paths(&v).contains(&".pi") && !paths(&v).contains(&".gemini"));
        let v = app.save_host_env(&json!({ "paths": null })).unwrap();
        assert_eq!((paths(&v), v["defaults"].as_bool()), (DEFAULTS.to_vec(), Some(true)));
        // Changed back by hand is the defaults too.
        app.save_host_env(&json!({ "paths": DEFAULTS[1..] })).unwrap();
        assert_eq!(app.save_host_env(&json!({ "paths": DEFAULTS })).unwrap()["defaults"], true);
        // Taken out where it was a default, or before it was none here: the list is the defaults.
        app.k.db.put_config(ConfigKind::HostEnv, ID, &json!({ "added": [], "removed": [".was"] }), 0).unwrap();
        assert_eq!(app.host_env().unwrap()["defaults"], true);
    }

    /// A folder the person adds over defaults stands for them on the list; taken out again, they
    /// are back.
    #[test]
    fn a_folder_over_defaults_covers_them() {
        let dir = janus_base::testkit::scratch::dir("a_folder_over_defaults_covers_them");
        let app = crate::testkit::agents(&dir);
        let v = app.host_env().unwrap();
        let before = paths(&v);
        let with = [&before[..], &[".config"]].concat();
        let v = app.save_host_env(&json!({ "paths": with })).unwrap();
        assert!(paths(&v).contains(&".config") && !paths(&v).iter().any(|p| p.starts_with(".config/")));
        let without: Vec<&str> = paths(&v).into_iter().filter(|p| *p != ".config").collect();
        let v = app.save_host_env(&json!({ "paths": without })).unwrap();
        assert_eq!((paths(&v), v["defaults"].as_bool()), (before, Some(true)));
    }

    /// OpenCode's data linked into its sandbox while the person had it off the list goes when the
    /// agent next starts: only the link, never what it points to, and what the agent had there
    /// itself is back. An agent of another kind gets it now, its own kept aside.
    #[test]
    fn links_to_an_agents_own_data_are_taken_back() {
        let dir = janus_base::testkit::scratch::dir("links_to_an_agents_own_data_are_taken_back");
        let app = crate::testkit::agents(&dir.join("janus"));
        let home = app.k.cfg.host_home.clone();
        let (opencode, codex) = (stored(&app, "oc", AgentKind::Opencode), stored(&app, "cx", AgentKind::Codex));
        let theirs = [
            ".local/share/opencode/auth.json",
            ".local/state/opencode/service.json",
            ".cache/opencode/models.json",
            ".aws/credentials",
        ];
        for f in theirs {
            std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
            std::fs::write(home.join(f), "theirs").unwrap();
        }
        let own = |s: &Sandbox| s.home.join(theirs[0]);
        for s in [&opencode, &codex] {
            std::fs::create_dir_all(own(s).parent().unwrap()).unwrap();
            std::fs::write(own(s), "own").unwrap();
        }
        // The mirror as it was made with these three taken out of the list, and a session of then.
        let defaults: Vec<String> = DEFAULTS.iter().map(|p| p.to_string()).collect();
        assert!(mirrored(&opencode.home, &home, defaults).is_empty());
        assert_eq!(std::fs::read_to_string(own(&opencode)).unwrap(), "theirs");
        std::fs::write(own(&opencode).with_file_name("opencode.db"), "a session of then").unwrap();

        app.sandbox_env("oc", AgentKind::Opencode).unwrap();
        assert_eq!(std::fs::read_to_string(own(&opencode)).unwrap(), "own", "signed in as it was in Janus");
        assert!(!present(&aside(own(&opencode).parent().unwrap())), "put back, not copied");
        for p in [".local/state/opencode", ".cache/opencode"] {
            assert!(!present(&opencode.home.join(p)), "{p}");
        }
        assert!(leads_to(&opencode.home.join(".aws"), &home.join(".aws")), "the rest is linked");
        std::fs::write(own(&opencode), "own, renewed").unwrap();
        app.sandbox_env("cx", AgentKind::Codex).unwrap();
        assert_eq!(std::fs::read_to_string(own(&codex)).unwrap(), "theirs", "another kind runs the person's");
        assert_eq!(std::fs::read_to_string(aside(own(&codex).parent().unwrap()).join("auth.json")).unwrap(), "own");
        for f in theirs {
            assert_eq!(std::fs::read_to_string(home.join(f)).unwrap(), "theirs", "{f}");
        }
        let session = home.join(".local/share/opencode/opencode.db");
        assert_eq!(std::fs::read_to_string(session).unwrap(), "a session of then", "what it wrote there stays");
    }

    /// Janus's data is never mirrored: the default place, whichever home is in use, and the home in
    /// use where it is elsewhere in the home folder. Neither can be added or taken out.
    #[test]
    fn janus_data_is_always_hidden() {
        let dir = janus_base::testkit::scratch::dir("janus_data_is_always_hidden");
        let host = dir.join("host-home");
        for (home, said) in [
            (host.join(".janus"), vec![".janus"]),
            (host.join(".janus/dev"), vec![".janus"]),
            (host.join("work/janus"), vec![".janus", "work/janus"]),
            (dir.join("elsewhere"), vec![".janus"]),
        ] {
            let app = crate::testkit::agents_with(&home, |c| c.host_home = host.clone());
            std::fs::create_dir_all(host.join(".janus/data")).unwrap();
            assert_eq!(app.host_env().unwrap()["janus"], json!(said), "{}", home.display());
            app.save_host_env(&json!({ "paths": [] })).unwrap();
            let mut agent = app.k.cfg.layout.agent_sandbox("a1");
            app.link_host(&mut agent, Some(AgentKind::Codex)).unwrap();
            for p in &said {
                assert!(!present(&agent.home.join(p)), "{p} with the home in {}", home.display());
                let err = app.save_host_env(&json!({ "paths": [format!("{p}/data")] })).unwrap_err().to_string();
                assert!(err.contains("Janus 的数据目录"), "{err}");
            }
        }
    }

    /// A command tried from the settings runs as the person and as an agent, each with its output.
    #[tokio::test]
    async fn a_command_runs_as_the_person_and_as_an_agent() {
        let dir = janus_base::testkit::scratch::dir("a_command_runs_as_the_person_and_as_an_agent");
        let app = crate::testkit::agents(&dir);
        std::fs::create_dir_all(app.k.cfg.host_home.join(".codex")).unwrap();
        std::fs::write(app.k.cfg.host_home.join(".codex/config.toml"), "codex").unwrap();
        std::fs::write(app.k.cfg.host_home.join(".vimrc"), "vim").unwrap();
        let both = match Os::HERE {
            Os::Macos => "cat ~/.vimrc && cat ~/.codex/config.toml",
            Os::Windows => "cat ~/.vimrc; if ($?) { cat ~/.codex/config.toml }",
        };
        let v = app.try_host_command(both).await.unwrap();
        let said = v["host"]["output"].as_str().unwrap().replace(['\r', '\n'], "");
        assert_eq!((v["host"]["code"].as_i64(), said.as_str()), (Some(0), "vimcodex"), "{v}");
        assert_eq!(v["agent"]["code"].as_i64(), Some(1), "~/.codex is hidden by default: {v}");
        assert!(v["agent"]["output"].as_str().unwrap().starts_with("vim"), "{v}");
        assert!(app.try_host_command("  ").await.is_err());
    }

    /// What is on the list is kept, what is in it and what a link on it leads to; one beside it with a longer name is
    /// not, nor a default the person took out.
    #[test]
    fn a_file_kept_from_agents_is_known_by_where_it_is() {
        let dir = janus_base::testkit::scratch::dir("host_env_kept");
        let app = crate::testkit::agents(&dir.join("home"));
        let home = app.k.cfg.host_home.clone();
        for at in ["private/a.txt", "private-not/a.txt", "elsewhere/b.txt"] {
            std::fs::create_dir_all(home.join(at).parent().unwrap()).unwrap();
            std::fs::write(home.join(at), "x").unwrap();
        }
        janus_base::sys::link(home.join("elsewhere"), home.join("linked")).unwrap();
        let kept = |at: &str| app.is_kept_from_agents(&home.join(at).real_path().unwrap()).unwrap();
        assert!(!kept("private/a.txt"));
        app.save_host_env(&json!({ "paths": ["private", "linked"] })).unwrap();
        assert!(kept("private/a.txt") && kept("private") && !kept("private-not/a.txt"));
        assert!(kept("linked/b.txt") && kept("elsewhere/b.txt"));
        let codex = home.real_path().unwrap().join(".codex/auth.json");
        assert!(!app.is_kept_from_agents(&codex).unwrap(), "taken out of the list");
        app.save_host_env(&json!({ "paths": null })).unwrap();
        assert!(app.is_kept_from_agents(&codex).unwrap() && !kept("private/a.txt"));
    }
}
