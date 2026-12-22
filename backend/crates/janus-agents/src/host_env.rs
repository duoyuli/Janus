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
use janus_base::turn::Turns;
use janus_base::util::now_ms;
use janus_store::ConfigKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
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

/// The paths hidden by default, whether or not they are on this Mac: where each kind of agent
/// Janus runs keeps its setup.
// @project-doc docs/operations/20261031-security.md#agent_paths
pub fn default_hidden() -> Vec<&'static str> {
    let paths: BTreeSet<&str> = AgentKind::ALL.iter().flat_map(|k| k.profile().host_paths).copied().collect();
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

/// Folders whose entries are mirrored one by one rather than linked whole: a sandbox's XDG
/// directories live in them, and they hold other agents' and tools' settings side by side.
const SPLIT: &[&str] =
    &[".cache", ".config", ".local", ".local/share", ".local/state", "Library", "Library/Application Support"];

/// What is never linked: the Trash, which macOS keeps from other processes anyway.
const SKIP: &[&str] = &[".Trash"];

/// A path in the home folder, as stored: relative, with `/` between its parts. `~/` in front is
/// taken off; an absolute path or one that climbs out (`..`) is refused.
pub fn normalize(path: &str) -> Result<String> {
    let p = path.trim();
    let p = p.strip_prefix("~/").unwrap_or(p).trim_end_matches('/');
    if p.is_empty() || p == "~" {
        bail!("请填写用户目录下的一个路径，例如 .aws");
    }
    let mut parts = vec![];
    for c in Path::new(p).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => bail!("{path} 不是用户目录下的路径：只能填 ~/ 之后的部分，不能用 .."),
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
struct Rules {
    hidden: Vec<String>,
}

impl Rules {
    fn hidden(&self, rel: &str) -> bool {
        SKIP.contains(&rel) || self.hidden.iter().any(|h| within(rel, h))
    }

    /// A folder mirrored entry by entry: a wide one, or one with something hidden inside.
    fn split(&self, rel: &str) -> bool {
        SPLIT.contains(&rel) || self.hidden.iter().any(|h| h != rel && within(h, rel))
    }
}

/// The name a sandbox's own file or folder is kept under while the person's is linked there.
fn aside(at: &Path) -> PathBuf {
    let mut name = at.file_name().unwrap_or_default().to_os_string();
    name.push(".janus-own");
    at.with_file_name(name)
}

fn ours(at: &Path, target: &Path) -> bool {
    std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink())
        && std::fs::read_link(at).is_ok_and(|t| t == target)
}

/// Link `rel` of `home` into `sandbox` at the same place. What the sandbox had there itself is
/// kept aside (`aside`) and comes back when the path is hidden.
fn link(sandbox: &Path, home: &Path, rel: &str) -> Result<()> {
    let (at, target) = (sandbox.join(rel), home.join(rel));
    match std::fs::symlink_metadata(&at) {
        Ok(m) if m.file_type().is_symlink() => {
            if std::fs::read_link(&at)? == target {
                return Ok(());
            }
            std::fs::remove_file(&at)?;
        }
        // A folder mirrored entry by entry before (something in it was hidden) holds only links
        // Janus made: it goes, the whole folder is linked now.
        Ok(m) if m.is_dir() && only_ours(&at, &target) => {
            for e in std::fs::read_dir(&at)?.flatten() {
                std::fs::remove_file(e.path())?;
            }
            std::fs::remove_dir(&at)?;
        }
        Ok(_) => {
            let kept = aside(&at);
            if present(&kept) {
                bail!("{} 已有自己的 {rel}，也已经存过一份，没有链接", sandbox.display());
            }
            std::fs::rename(&at, &kept)?;
        }
        Err(_) => {}
    }
    std::os::unix::fs::symlink(&target, &at)?;
    Ok(())
}

/// Whether folder `at` holds nothing but links Janus made to what is in `target`.
fn only_ours(at: &Path, target: &Path) -> bool {
    std::fs::read_dir(at).is_ok_and(|entries| entries.flatten().all(|e| ours(&e.path(), &target.join(e.file_name()))))
}

/// Take back the link `link` made, and put back what the sandbox kept aside. Anything else at
/// `rel` (the sandbox's own) is left alone; the person's own files are never touched.
fn unlink(sandbox: &Path, home: &Path, rel: &str) -> Result<()> {
    let at = sandbox.join(rel);
    if ours(&at, &home.join(rel)) {
        std::fs::remove_file(&at)?;
        let kept = aside(&at);
        if present(&kept) {
            std::fs::rename(&kept, &at)?;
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
        Ok(m) if m.file_type().is_symlink() && ours(&at, &home.join(rel)) => std::fs::remove_file(&at)?,
        Ok(_) => std::fs::rename(&at, aside(&at))?,
        Err(_) => {}
    }
    std::fs::create_dir_all(&at)?;
    Ok(())
}

/// Make `sandbox` mirror `home` but what `rules` hide, in folder `dir`: each entry is linked, a
/// split folder is mirrored in turn, and links to what is now hidden or gone are taken back.
/// Problems with single entries are collected, not fatal: the rest is still mirrored.
fn mirror_dir(sandbox: &Path, home: &Path, dir: &str, rules: &Rules, problems: &mut Vec<String>) {
    let join = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    let mut seen = BTreeSet::new();
    for e in std::fs::read_dir(home.join(dir)).into_iter().flatten().flatten() {
        let rel = join(&e.file_name().to_string_lossy());
        seen.insert(rel.clone());
        let done = if rules.hidden(&rel) {
            unlink(sandbox, home, &rel)
        } else if rules.split(&rel) && e.file_type().is_ok_and(|t| t.is_dir()) {
            real_dir(sandbox, home, &rel).map(|()| mirror_dir(sandbox, home, &rel, rules, problems))
        } else {
            link(sandbox, home, &rel)
        };
        if let Err(err) = done {
            problems.push(format!("~/{rel}：{err:#}"));
        }
    }
    for e in std::fs::read_dir(sandbox.join(dir)).into_iter().flatten().flatten() {
        let rel = join(&e.file_name().to_string_lossy());
        if !seen.contains(&rel)
            && let Err(err) = unlink(sandbox, home, &rel)
        {
            problems.push(format!("~/{rel}：{err:#}"));
        }
    }
}

/// Make the sandbox HOME `sandbox` mirror `home`, but what `hidden` names.
fn mirror(sandbox: &Path, home: &Path, hidden: Vec<String>) -> Vec<String> {
    let mut problems = vec![];
    if let Err(err) = std::fs::create_dir_all(sandbox) {
        problems.push(format!("{}：{err:#}", sandbox.display()));
        return problems;
    }
    mirror_dir(sandbox, home, "", &Rules { hidden }, &mut problems);
    problems
}

/// A command's exit code and output, cut to a readable length.
async fn run(command: &str, env: Option<&[(String, String)]>, cwd: &Path) -> Value {
    let mut cmd = tokio::process::Command::new("/bin/sh");
    cmd.args(["-c", command]).current_dir(cwd).stdin(std::process::Stdio::null()).kill_on_drop(true);
    if let Some(env) = env {
        cmd.env_clear().envs(env.iter().cloned());
    }
    match tokio::time::timeout(TRY_FOR, cmd.output()).await {
        Err(_) => json!({ "code": null, "output": format!("{} 秒没有结束，已停止", TRY_FOR.as_secs()) }),
        Ok(Err(err)) => json!({ "code": null, "output": format!("运行失败：{err}") }),
        Ok(Ok(out)) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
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
    fn hidden_from(&self, kind: Option<AgentKind>) -> Result<Vec<String>> {
        let mut hidden = self.hidden_changes()?.all();
        hidden.extend(self.janus_in_host());
        hidden.extend(kind.into_iter().flat_map(|k| k.profile().never_linked).map(|p| p.to_string()));
        Ok(hidden)
    }

    /// Where Janus keeps its data in the home folder, never mirrored: the default place, and the
    /// home in use when it is elsewhere in the home folder (a sandbox lives in it, and would hold
    /// itself).
    fn janus_in_host(&self) -> Vec<String> {
        let home = self.k.cfg.layout.home();
        let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
        let host = self.k.cfg.host_home.canonicalize().unwrap_or_else(|_| self.k.cfg.host_home.clone());
        let used = home.strip_prefix(&host).ok().map(|r| r.to_string_lossy().to_string()).filter(|r| !r.is_empty());
        let elsewhere = used.filter(|u| !within(u, DEFAULT_HOME));
        [DEFAULT_HOME.to_string()].into_iter().chain(elsewhere).collect()
    }

    /// A path as the settings give it: under the home folder, or a full path in it (what the
    /// system's open panel picks), which is made relative to it.
    fn in_host_home(&self, path: &str) -> Result<String> {
        if !path.starts_with('/') {
            return Ok(path.to_string());
        }
        let host = &self.k.cfg.host_home;
        let real = host.canonicalize().unwrap_or_else(|_| host.clone());
        let p = Path::new(path);
        match p.strip_prefix(host).or_else(|_| p.strip_prefix(&real)) {
            Ok(rel) if !rel.as_os_str().is_empty() => Ok(rel.to_string_lossy().to_string()),
            _ => bail!("{path} 不在用户目录（{}）里，不能加", host.display()),
        }
    }

    /// Mirror the person's home into a sandbox about to be used, an agent's of `kind` or, with none,
    /// one that is no agent's (an MCP server's, the settings' try). Entries that cannot be linked are
    /// written to the log; the process starts without them.
    // @project-doc docs/operations/20261031-security.md#host_env
    pub fn link_host(&self, sandbox: &Sandbox, kind: Option<AgentKind>) -> Result<()> {
        let hidden = self.hidden_from(kind)?;
        let _one = self.host_mirror.0.take();
        for p in mirror(&sandbox.home, &self.k.cfg.host_home, hidden) {
            janus_base::config::log(format!("没能把 {p} 链接进 {}", sandbox.home.display()));
        }
        Ok(())
    }

    /// The settings page's view: the hidden list, each path with why it is on it
    /// (`Why`) and whether it is on this Mac
    /// right now; Janus's own data, hidden always; whether the list is still the defaults.
    pub fn host_env(&self) -> Result<Value> {
        let (changes, defaults) = (self.hidden_changes()?, default_hidden());
        let hidden: Vec<Value> = changes
            .shown()
            .iter()
            .map(|p| {
                let why = if defaults.iter().any(|d| d == p) { Why::Agent } else { Why::Custom };
                json!({ "path": p, "why": why, "here": present(&self.k.cfg.host_home.join(p)) })
            })
            .collect();
        Ok(json!({ "hidden": hidden, "janus": self.janus_in_host(), "defaults": changes.none() }))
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
                    bail!("~/{p} 是 Janus 的数据目录（或包含它），本来就不带给 Agent，不用再加");
                }
                if !wanted.contains(&p) {
                    wanted.push(p);
                }
            }
            let defaults = default_hidden();
            for a in &wanted {
                let inside = |b: &&String| *b != a && within(b, a) && !defaults.iter().any(|d| d == b);
                if let Some(b) = wanted.iter().find(inside) {
                    bail!("~/{b} 在 ~/{a} 里面，加 ~/{a} 就够了");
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
            let sandbox = self.k.cfg.layout.agent_sandbox(&agent.id);
            // One that never ran has no HOME yet: its first start makes it.
            if sandbox.home.is_dir() {
                self.link_host(&sandbox, Some(agent.kind))?;
            }
        }
        for home in self.k.cfg.layout.server_homes() {
            self.link_host(&Sandbox { home, tmp: PathBuf::new() }, None)?;
        }
        self.host_env()
    }

    /// Run `command` (`/bin/sh -c`) twice: as this Mac's user (Janus's environment, in the home
    /// folder) and as an agent would (a sandbox of its own, without what is on the list), and say how
    /// each went, so the person sees whether a tool works for agents.
    pub async fn try_host_command(&self, command: &str) -> Result<Value> {
        if command.trim().is_empty() {
            bail!("请填写要试的命令，例如 gh auth status");
        }
        let probe = self.k.cfg.layout.host_probe();
        let env = crate::sandbox::sandbox_vars(&probe)?;
        self.link_host(&probe, None)?;
        let mut mine: Vec<(String, String)> = std::env::vars().filter(|(k, _)| k != "HOME").collect();
        mine.push(("HOME".into(), self.k.cfg.host_home.to_string_lossy().to_string()));
        let (host, agent) =
            tokio::join!(run(command, Some(&mine), &self.k.cfg.host_home), run(command, Some(&env), &probe.home));
        Ok(json!({ "host": host, "agent": agent }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(hidden: &[&str]) -> Rules {
        Rules { hidden: hidden.iter().map(|s| s.to_string()).collect() }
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
        std::fs::write(home.join(".gitconfig"), "[user]").unwrap();
        // The sandbox made its own before: a signed-out profile, and its XDG folder.
        std::fs::create_dir_all(sandbox.join(".lark-cli")).unwrap();
        std::fs::write(sandbox.join(".lark-cli/config.json"), "own").unwrap();
        std::fs::create_dir_all(sandbox.join(".config")).unwrap();

        let hidden = vec![".codex".to_string(), ".config/claude".to_string()];
        assert!(mirror(&sandbox, &home, hidden.clone()).is_empty());
        assert_eq!(std::fs::read_to_string(sandbox.join(".config/gh/hosts.yml")).unwrap(), "github.com");
        assert!(
            std::fs::symlink_metadata(sandbox.join(".config")).unwrap().is_dir(),
            "a wide folder is mirrored entry by entry"
        );
        assert!(ours(&sandbox.join(".gitconfig"), &home.join(".gitconfig")));
        assert!(ours(&sandbox.join(KEYCHAIN), &home.join(KEYCHAIN)));
        assert!(ours(
            &sandbox.join("Library/Application Support/lark-cli"),
            &home.join("Library/Application Support/lark-cli")
        ));
        assert!(!present(&sandbox.join(".codex")) && !present(&sandbox.join(".config/claude")), "agents' own stay out");
        assert_eq!(std::fs::read_to_string(sandbox.join(".lark-cli.janus-own/config.json")).unwrap(), "own");
        assert!(mirror(&sandbox, &home, hidden).is_empty(), "mirroring again changes nothing");

        // Hidden later: the link goes and the sandbox's own comes back; gone from home: link goes.
        std::fs::remove_file(home.join(".gitconfig")).unwrap();
        assert!(mirror(&sandbox, &home, vec![".lark-cli".into(), ".config/gh/hosts.yml".into()]).is_empty());
        assert_eq!(std::fs::read_to_string(sandbox.join(".lark-cli/config.json")).unwrap(), "own");
        assert!(!present(&sandbox.join(".gitconfig")));
        assert!(
            std::fs::symlink_metadata(sandbox.join(".config/gh")).unwrap().is_dir(),
            "split to hide one file inside"
        );
        assert!(!present(&sandbox.join(".config/gh/hosts.yml")));
        assert!(ours(&sandbox.join(".codex"), &home.join(".codex")), "no longer hidden");
        assert!(home.join(".config/gh/hosts.yml").exists() && home.join(".lark-cli").exists(), "the person's own stay");
        // Shown again: the folder split for it is one link again.
        assert!(mirror(&sandbox, &home, vec![]).is_empty());
        assert!(ours(&sandbox.join(".config/gh"), &home.join(".config/gh")));
    }

    const KEYCHAIN: &str = "Library/Keychains";

    /// The default list, one by one: nothing more, nothing less.
    const DEFAULTS: [&str; 8] =
        [".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".grok", ".pi"];

    /// An agent of `kind` as stored, and its sandbox.
    fn stored(app: &Agents, id: &str, kind: AgentKind) -> Sandbox {
        let agent = crate::testkit::test_agent(id, kind.as_str(), json!({}));
        app.k.db.put_config(ConfigKind::Agent, id, &agent, 0).unwrap();
        app.k.cfg.layout.agent_sandbox(id)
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

        let agent = stored(&app, "a1", AgentKind::Codex);
        app.link_host(&agent, Some(AgentKind::Codex)).unwrap();
        let server = app.k.cfg.layout.server_sandbox("m1");
        app.link_host(&server, None).unwrap();
        for at in [&agent.home, &server.home] {
            assert!(ours(&at.join(".config/gh"), &home.join(".config/gh")));
            assert!(ours(&at.join(".aws"), &home.join(".aws")), "credentials are not hidden by default");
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
            assert!(ours(&at.join(".aws"), &home.join(".aws")) && ours(&at.join(".codex"), &home.join(".codex")));
        }

        // A full path in the home folder, as the open panel picks it, is made relative.
        let full = home.join(".aws").to_string_lossy().to_string();
        let v = app.save_host_env(&json!({ "paths": [full] })).unwrap();
        assert_eq!(v["hidden"][0]["path"], ".aws");
        for (bad, why) in [
            (json!([".config", ".config/gh"]), "在 ~/.config 里面"),
            (json!(["../x"]), "不是用户目录下的路径"),
            (json!(["/etc"]), "不在用户目录"),
        ] {
            let err = app.save_host_env(&json!({ "paths": bad })).unwrap_err().to_string();
            assert!(err.contains(why), "{bad}: {err}");
        }
        app.save_host_env(&json!({ "paths": null })).unwrap();
        assert_eq!(app.host_env().unwrap()["defaults"], true, "null goes back to the defaults");
    }

    fn paths(v: &Value) -> Vec<&str> {
        v["hidden"].as_array().unwrap().iter().map(|h| h["path"].as_str().unwrap()).collect()
    }

    /// The defaults are exactly eight paths. What each kind of agent never gets linked is named here
    /// one by one, so that none goes missing: a new kind has to be added to this list too.
    #[test]
    fn eight_paths_are_hidden_by_default_and_each_kind_never_gets_its_own() {
        let never = |kind: AgentKind| -> &[&str] {
            match kind {
                AgentKind::Codex => &[".config/codex"],
                AgentKind::Claude => &[
                    ".claude.json.backup",
                    ".config/claude",
                    "Library/Caches/claude-cli-nodejs",
                    "Library/Application Support/Claude",
                ],
                AgentKind::Pi | AgentKind::Antigravity => &[],
                AgentKind::Opencode => {
                    &[".local/share/opencode", ".local/state/opencode", ".cache/opencode", ".opencode"]
                }
                AgentKind::Grok => &[".config/grove", ".local/share/grove", ".cursor"],
            }
        };
        assert_eq!(default_hidden(), DEFAULTS);
        for kind in AgentKind::ALL.iter().copied() {
            assert_eq!(kind.profile().never_linked, never(kind), "{kind:?}");
            for p in never(kind) {
                assert_eq!(normalize(p).unwrap(), *p);
                assert!(!DEFAULTS.iter().any(|d| within(p, d)), "{kind:?}: ~/{p} is on the list already");
            }
        }
        for p in DEFAULTS {
            assert_eq!(normalize(p).unwrap(), p);
            assert!(!DEFAULTS.iter().any(|o| *o != p && within(p, o)), "{p} is on the list once");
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
        let server = app.k.cfg.layout.server_sandbox("m1");
        app.link_host(&server, None).unwrap();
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
        at.canonicalize().is_ok_and(|a| a == target.canonicalize().unwrap())
    }

    /// Someone who changed the list still gets the defaults they never saw, what they took out
    /// stays out, and only `null` brings it back, to the eight.
    #[test]
    fn a_changed_list_follows_the_defaults() {
        let dir = janus_base::testkit::scratch::dir("a_changed_list_follows_the_defaults");
        let app = crate::testkit::agents(&dir);
        assert_eq!(paths(&app.host_env().unwrap()), DEFAULTS);
        // As if every other default had come since.
        app.k.db.put_config(ConfigKind::HostEnv, ID, &json!({ "added": ["notes"], "removed": [".pi"] }), 0).unwrap();
        let v = app.host_env().unwrap();
        assert_eq!(paths(&v), [&DEFAULTS[..7], &["notes"]].concat());
        assert_eq!(v["defaults"], false);
        // Another change does not bring it back; adding it does.
        let mut next: Vec<&str> = paths(&v).into_iter().filter(|p| *p != ".grok").collect();
        let v = app.save_host_env(&json!({ "paths": next })).unwrap();
        assert_eq!(paths(&v), [&DEFAULTS[..6], &["notes"]].concat());
        next.push(".pi");
        let v = app.save_host_env(&json!({ "paths": next })).unwrap();
        assert!(paths(&v).contains(&".pi") && !paths(&v).contains(&".grok"));
        let v = app.save_host_env(&json!({ "paths": null })).unwrap();
        assert_eq!((paths(&v), v["defaults"].as_bool()), (DEFAULTS.to_vec(), Some(true)));
        // Changed back by hand is the defaults too.
        app.save_host_env(&json!({ "paths": DEFAULTS[1..] })).unwrap();
        assert_eq!(app.save_host_env(&json!({ "paths": DEFAULTS })).unwrap()["defaults"], true);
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
        let eight: Vec<String> = DEFAULTS.iter().map(|p| p.to_string()).collect();
        assert!(mirror(&opencode.home, &home, eight).is_empty());
        assert_eq!(std::fs::read_to_string(own(&opencode)).unwrap(), "theirs");
        std::fs::write(own(&opencode).with_file_name("opencode.db"), "a session of then").unwrap();

        app.sandbox_env("oc", AgentKind::Opencode).unwrap();
        assert_eq!(std::fs::read_to_string(own(&opencode)).unwrap(), "own", "signed in as it was in Janus");
        assert!(!present(&aside(own(&opencode).parent().unwrap())), "put back, not copied");
        for p in [".local/state/opencode", ".cache/opencode"] {
            assert!(!present(&opencode.home.join(p)), "{p}");
        }
        assert!(ours(&opencode.home.join(".aws"), &home.join(".aws")), "the rest is linked");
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
            let agent = app.k.cfg.layout.agent_sandbox("a1");
            app.link_host(&agent, Some(AgentKind::Codex)).unwrap();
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
        std::fs::write(app.k.cfg.host_home.join(".gitconfig"), "git").unwrap();
        let v = app.try_host_command("cat ~/.gitconfig && cat ~/.codex/config.toml").await.unwrap();
        assert_eq!((v["host"]["code"].as_i64(), v["host"]["output"].as_str()), (Some(0), Some("gitcodex")));
        assert_eq!(v["agent"]["code"].as_i64(), Some(1), "~/.codex is hidden by default: {v}");
        assert!(v["agent"]["output"].as_str().unwrap().starts_with("git"), "{v}");
        assert!(app.try_host_command("  ").await.is_err());
    }
}
