//! Where everything in Janus home lives. Every path Janus reads or writes there comes from a
//! method here; no other code joins names onto the home. The top level sorts by what losing a
//! thing costs, so a person can tell from the name what to back up and what may go:
//!
//! - `data/`: cannot be made again. Backing up Janus means backing up this.
//! - `work/`: the directories agents work in, one per run or chat.
//! - `cache/`: made again when needed; may go whenever Janus is stopped.
//! - `tmp/`: scratch of running processes; emptied each time Janus starts.
//! - `logs/`, `backups/`, `bin/`, `config.toml`, `janus.pid`.
//! - `README.md`: the same for whoever opens the folder, written by Janus.
//!
//! Inside a category, what belongs to one object (an agent, a run, a chat, a library item) sits
//! under that object's id, and `*_paths` lists everything an object owns, so deleting it is
//! deleting those paths.

use crate::sys::RealPath;
use std::path::{Path, PathBuf};

/// The paths in Janus home. They are on record as absolute paths in the database, in events and in
/// the agents' own files, so a path that changes here comes with a data upgrade that moves the files
/// and rewrites them (`Relocation` in `janus-migrations`).
// @project-doc docs/operations/20261031-deployment.md#new_files
#[derive(Clone, Debug)]
pub struct Layout {
    home: PathBuf,
}

/// The names that may stand at the top of Janus home. Anything else there is not Janus's.
pub(crate) const TOP: &[&str] =
    &["README.md", "config.toml", "janus.pid", "bin", "data", "work", "cache", "tmp", "logs", "backups"];

impl Layout {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Layout { home: home.into() }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// What stands at the top of the home that is not one of `TOP` (Finder's `.DS_Store` aside):
    /// something a person or another program put there, or left over from an older layout.
    pub fn foreign(&self) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(&self.home)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != ".DS_Store" && !TOP.contains(&n.as_str()))
            .collect();
        out.sort();
        out
    }

    // ---- Top level

    pub(crate) fn config_file(&self) -> PathBuf {
        self.home.join("config.toml")
    }

    /// What each folder here is for, for the person who opens the home: written by Janus at each start
    /// and when the app's language changes (`Kernel::write_home_readme`).
    pub fn readme(&self) -> PathBuf {
        self.home.join("README.md")
    }

    /// The single-instance lock; it also names the owner's pid for the app.
    pub fn pid_file(&self) -> PathBuf {
        self.home.join("janus.pid")
    }

    /// Copies of the database taken before a data upgrade.
    pub fn backups(&self) -> PathBuf {
        self.home.join("backups")
    }

    fn data(&self) -> PathBuf {
        self.home.join("data")
    }

    pub fn db(&self) -> PathBuf {
        self.data().join("janus.db")
    }

    /// There while the database is still to be written anew, without the values an upgrade took out.
    pub fn rewrite_owed(&self) -> PathBuf {
        self.data().join("rewrite-owed")
    }

    /// The data version the upgrade under way started from, there until it is done: several starts, of
    /// several versions of Janus, when it fails on the way.
    pub fn upgrade_from(&self) -> PathBuf {
        self.data().join("upgrade-from")
    }

    /// The directories agents work in, one per record (`record_dirs`).
    pub fn work(&self) -> PathBuf {
        self.home.join("work")
    }

    /// Emptied when Janus starts: nothing runs yet that could be using it.
    pub fn tmp(&self) -> PathBuf {
        self.home.join("tmp")
    }

    /// The address the Janus serving this home listens on, written once it listens: the `janus`
    /// command finds it there when the app started it on another port than the configured one.
    pub fn addr_file(&self) -> PathBuf {
        self.tmp().join("janus.addr")
    }

    pub fn logs(&self) -> PathBuf {
        self.home.join("logs")
    }

    /// Janus's own log.
    pub fn janus_log(&self) -> PathBuf {
        self.logs().join("janus.log")
    }

    /// The credentials Janus keeps, one owner-only directory for all of them.
    pub fn secrets(&self) -> PathBuf {
        self.data().join("secrets")
    }

    /// The local token (`0600`): what the app on this Mac and the `janus` command send to be let
    /// in as this Mac's own programs. Made when Janus first starts, kept across restarts.
    pub fn local_token(&self) -> PathBuf {
        self.secrets().join("local-token")
    }

    // ---- Agents

    /// What Janus keeps for one agent: `config/` and `home/`.
    pub fn agent(&self, id: &str) -> PathBuf {
        self.agents().join(id)
    }

    /// Where each agent's own folder (`agent`) is.
    pub fn agents(&self) -> PathBuf {
        self.data().join("agents")
    }

    /// The agent's own configuration directory (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`): its sign-in,
    /// settings and session transcripts.
    pub fn agent_config(&self, id: &str) -> PathBuf {
        self.agent(id).join("config")
    }

    /// `HOME` and the XDG directories of the agent's processes: what it installs for itself.
    pub fn agent_home(&self, id: &str) -> PathBuf {
        self.agent(id).join("home")
    }

    /// On record once this Mac was signed in, through Janus, to the one account all agents of `kind`
    /// share: an empty file, the sign-in itself being where the agent's maker keeps it. Never taken
    /// back: signed out elsewhere, it still reads as signed in until a check fails.
    pub fn shared_sign_in(&self, kind: &str) -> PathBuf {
        self.data().join("shared-sign-ins").join(kind)
    }

    /// The credential fields of the agent and the private variables of its environment (`0600`).
    pub fn agent_secrets(&self, id: &str) -> PathBuf {
        self.secrets().join("agents").join(format!("{id}.json"))
    }

    pub fn agent_tmp(&self, id: &str) -> PathBuf {
        self.tmp().join("agents").join(id)
    }

    /// The empty folder the session of a configuration check works in.
    pub fn agent_check(&self, id: &str) -> PathBuf {
        self.agent_tmp(id).join("probe")
    }

    /// The configuration check's output.
    pub fn agent_logs(&self, id: &str) -> PathBuf {
        self.logs().join("agents").join(id)
    }

    /// Where the agent's processes live: its `HOME` and its temp dir.
    pub fn agent_sandbox(&self, id: &str) -> Sandbox {
        Sandbox::new(self.agent_home(id), self.agent_tmp(id))
    }

    /// Everything one agent owns, removed with it.
    pub fn agent_paths(&self, id: &str) -> Vec<PathBuf> {
        vec![self.agent(id), self.agent_secrets(id), self.agent_tmp(id), self.agent_logs(id)]
    }

    // ---- Digital employees (employees)

    /// What Janus keeps for one digital employee besides its record: `avatar.png`.
    pub fn employee(&self, id: &str) -> PathBuf {
        self.data().join("employees").join(id)
    }

    /// The digital employee's own picture, a square PNG; none means it is drawn as a silhouette.
    pub fn employee_avatar(&self, id: &str) -> PathBuf {
        self.employee(id).join("avatar.png")
    }

    /// Everything one digital employee owns besides its record, removed with it.
    pub fn employee_paths(&self, id: &str) -> Vec<PathBuf> {
        vec![self.employee(id)]
    }

    // ---- Library

    /// Skill contents, by the hash of what they hold; written once, never changed.
    pub fn skills(&self) -> PathBuf {
        self.data().join("library").join("skills")
    }

    /// The checkout of one Git source.
    pub fn source(&self, id: &str) -> PathBuf {
        self.data().join("library").join("sources").join(id)
    }

    /// `HOME` of the command server the MCP router runs for one item, kept across runs so its
    /// caches and its own sign-in survive.
    pub fn server_home(&self, id: &str) -> PathBuf {
        self.data().join("library").join("mcp-servers").join(id)
    }

    /// The server's temp dir; `warm/` in it is the folder it is prepared in.
    pub fn server_tmp(&self, id: &str) -> PathBuf {
        self.tmp().join("mcp-servers").join(id)
    }

    /// The HOME of every MCP server there is one for.
    pub fn server_homes(&self) -> Vec<PathBuf> {
        let servers = std::fs::read_dir(self.data().join("library").join("mcp-servers"));
        servers.into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
    }

    /// Where a command tried from the settings runs as an agent would (`host_env`), mirrored
    /// afresh each time; cleared with the rest of `tmp/` at start.
    pub fn host_probe(&self) -> Sandbox {
        let dir = self.tmp().join("host-probe");
        Sandbox::new(dir.join("home"), dir.join("tmp"))
    }

    pub fn server_sandbox(&self, id: &str) -> Sandbox {
        Sandbox::new(self.server_home(id), self.server_tmp(id))
    }

    /// The environment and header values of one MCP server (`0600`).
    pub fn mcp_values(&self, id: &str) -> PathBuf {
        self.secrets().join("library").join(format!("{id}.json"))
    }

    /// The tool lists one MCP server gave, `<revision>.json`.
    pub fn mcp_tools(&self, id: &str) -> PathBuf {
        self.cache().join("mcp-tools").join(id)
    }

    /// The stderr of the server while it is prepared.
    pub fn library_log(&self, id: &str) -> PathBuf {
        self.logs().join("library").join(format!("{id}.log"))
    }

    /// Everything one library item owns besides its record, removed with it.
    pub fn item_paths(&self, id: &str) -> Vec<PathBuf> {
        vec![self.server_home(id), self.server_tmp(id), self.mcp_values(id), self.mcp_tools(id), self.library_log(id)]
    }

    // ---- Runs and chats

    /// Where Janus keeps record `id` of the kind whose folder is `group` (`RecordKind::dirs`).
    pub fn record_dirs(&self, group: &str, id: &str) -> RecordDirs {
        RecordDirs {
            data: self.data().join(group).join(id),
            work: self.work().join(group).join(id),
            logs: self.logs().join(group).join(id),
        }
    }

    /// The copies of the person's repositories that chats work in, one per chat (`chat_copy`): apart from
    /// `work/chats`, where each temporary chat has a directory of its own.
    pub fn chat_copies(&self) -> PathBuf {
        self.work().join("copies")
    }

    /// Chat `id`'s copy of the person's repository.
    pub fn chat_copy(&self, id: &str) -> PathBuf {
        self.chat_copies().join(id)
    }

    /// Changes never committed in the worktree of a run that was deleted, `<run>.patch`.
    pub fn deleted_runs(&self) -> PathBuf {
        self.data().join("deleted-runs")
    }

    // ---- Caches

    fn cache(&self) -> PathBuf {
        self.home.join("cache")
    }

    /// ACP runtimes, a directory per version.
    pub fn runtimes(&self) -> PathBuf {
        self.cache().join("runtimes")
    }

    /// The program that operates this computer, Codex Computer Use, a directory per version; each agent
    /// that uses it has a copy of its own in its configuration directory.
    pub fn computer_use(&self) -> PathBuf {
        self.cache().join("codex-computer-use")
    }

    pub fn runtime_log(&self, id: &str) -> PathBuf {
        self.logs().join("runtimes").join(format!("{id}.log"))
    }

    /// Model prices from models.dev.
    pub fn prices(&self) -> PathBuf {
        self.cache().join("prices.json")
    }

    // ---- The steward (`steward`)

    /// The steward's model key (`0600`), written when the person saves it, removed
    /// when they clear it or forget the steward.
    pub fn steward_key(&self) -> PathBuf {
        self.secrets().join("steward").join("key.json")
    }

    /// The token of the bot the person connected the steward to in the chat channel `channel`
    /// (`0600`), written when the binding is confirmed, removed when they disconnect or forget the
    /// steward.
    pub fn steward_channel(&self, channel: &str) -> PathBuf {
        self.secrets().join("steward").join(format!("{channel}.json"))
    }

    /// The sign-ins of the steward's connectors (`0600`), one file a source by its id: a token or
    /// header's value, an OAuth client and its tokens. Written when the person signs in, removed
    /// when they sign out, remove the source or forget the steward.
    pub fn steward_sources_secrets(&self) -> PathBuf {
        self.secrets().join("steward").join("sources")
    }

    pub fn steward_source_secrets(&self, id: &str) -> PathBuf {
        self.steward_sources_secrets().join(format!("{id}.json"))
    }

    /// The pictures of the steward's conversation, `<message>/<n>.<ext>`: kept with their
    /// message, removed when the conversation is cleared or the steward forgotten.
    pub fn steward_images(&self) -> PathBuf {
        self.data().join("steward").join("images")
    }

    /// The files the person sent the steward from a chat channel, `<message>/<n>` with what may be their
    /// extension, and beside each the words taken out of it: kept and removed as the pictures are.
    pub fn steward_files(&self) -> PathBuf {
        self.data().join("steward").join("files")
    }

    /// The copies of the files the steward is sending the person, each by its id: gone once it went, or
    /// is not to go any more.
    pub fn steward_outgoing(&self) -> PathBuf {
        self.data().join("steward").join("outgoing")
    }

    /// The person's wiki: one Markdown file a page, a Git repository whose history says
    /// who wrote what. The person may open and change it in any editor (Obsidian); removed when
    /// they forget the steward.
    pub fn steward_wiki(&self) -> PathBuf {
        self.data().join("steward").join("wiki")
    }

    /// The agent sessions the steward keeps whole (`0600`): a database of its own, so the backup before
    /// each upgrade does not copy it. Removed when they forget the steward.
    pub fn steward_sessions(&self) -> PathBuf {
        self.data().join("steward").join("sessions.db")
    }

    /// The steward's sidecar, one directory per version (`<version>/` with its `node_modules`),
    /// installed the first time the steward wakes; installing a new version removes the others.
    pub fn steward_sidecar(&self) -> PathBuf {
        self.cache().join("steward")
    }

    /// The steward's sidecar's working directory and `HOME`; empty, emptied with `tmp/`.
    pub fn steward_tmp(&self) -> PathBuf {
        self.tmp().join("steward")
    }

    /// Where the wiki's merge with the person's Git repository is made (a worktree of the wiki's
    /// repository), so the wiki's own files never hold a merge half done; emptied with `tmp/`.
    pub fn wiki_merge_tmp(&self) -> PathBuf {
        self.tmp().join("wiki-merge")
    }

    /// The sidecar's install output and its processes' stderr, appended.
    pub fn steward_log(&self) -> PathBuf {
        self.logs().join("steward.log")
    }

    /// Where the library's MCP servers the steward runs work, and what they answer `roots/list`
    /// with; emptied with `tmp/`.
    pub fn steward_servers_work(&self) -> PathBuf {
        self.tmp().join("steward-servers")
    }

    /// The stderr of a library MCP server the steward runs, by its name, appended.
    pub fn steward_server_log(&self, name: &str) -> PathBuf {
        self.logs().join("steward").join(format!("mcp-{name}.log"))
    }

    // ---- The macOS app's own (`JanusHome` writes them; the service only moves them)

    /// The app's own records, such as whether the macOS permission guidance was dealt with.
    pub fn app_state(&self) -> PathBuf {
        self.data().join("app")
    }

    /// In-app updates: the version being downloaded, and `previous/`.
    pub fn updates(&self) -> PathBuf {
        self.cache().join("updates")
    }

    // ---- Recognizing files Janus stored

    /// Whether `path` is a file at `data/<group>/<id>/<part>/…` for one of `groups`, `depth` names
    /// below the id; both sides resolved, so a link cannot lead out. Which records' files a client
    /// may read is `janus_model::record`'s (`is_output`, `is_attachment`).
    pub fn stored(&self, path: &Path, groups: &[&str], part: &str, depth: usize) -> bool {
        let Ok(path) = path.real_path() else { return false };
        groups.iter().any(|g| {
            let Ok(group) = self.data().join(g).real_path() else { return false };
            let Ok(rest) = path.strip_prefix(&group) else { return false };
            let parts: Vec<_> = rest.components().collect();
            parts.len() == depth + 1 && parts[1].as_os_str() == part && path.is_file()
        })
    }
}

/// Remove a file or a whole directory; one already gone is fine.
pub fn remove(path: &Path) {
    let _ = if path.is_dir() { crate::sys::remove_dir_all(path) } else { crate::sys::remove_file(path) };
}

/// The two places a sandboxed process (an agent's, or an MCP server's) gets: `HOME` with the XDG
/// directories under it, and `TMPDIR`.
#[derive(Clone, Debug)]
pub struct Sandbox {
    pub home: PathBuf,
    pub tmp: PathBuf,
    /// Variables its processes start with for files of the person's that are not linked into `home`
    /// (`sys::NAMED_FILES`); set as the person's home folder is mirrored there.
    pub named: Vec<(String, String)>,
}

impl Sandbox {
    pub fn new(home: PathBuf, tmp: PathBuf) -> Sandbox {
        Sandbox { home, tmp, named: vec![] }
    }
}

/// The three places of one run or chat. A goal run's `work` is its worktree (only on a Git
/// repository); a chat's is the scratch folder it works in.
#[derive(Clone, Debug)]
pub struct RecordDirs {
    /// What Janus recorded for it: bundles, attachments, outputs.
    pub data: PathBuf,
    pub work: PathBuf,
    /// The stderr of every process it started.
    pub logs: PathBuf,
}

impl RecordDirs {
    /// A member's resources, laid out the way its agent reads them.
    pub fn bundle(&self, member: &str) -> PathBuf {
        self.data.join("bundle").join(member)
    }

    /// Images pasted into the goal or a message, and the files the steward handed on with the work, each time's in a
    /// folder of their own.
    pub fn attachments(&self) -> PathBuf {
        self.data.join("attachments")
    }

    /// What one subtask's attempts left: their replies and diffs.
    pub fn outputs(&self, subtask: &str) -> PathBuf {
        self.data.join("outputs").join(subtask)
    }

    /// The pages its agents published, each version in a folder of its own (`artifacts`).
    pub fn artifacts(&self) -> PathBuf {
        self.data.join("artifacts")
    }

    /// What the whole run changed so far, against where it started: one diff per content.
    pub fn changes(&self) -> PathBuf {
        self.data.join("changes")
    }

    /// What Janus pushes to a goal's lead that waits on it with Claude Code's Monitor, one board
    /// push after another.
    pub fn lead_events(&self) -> PathBuf {
        self.data.join("lead-events")
    }

    /// One process's stderr.
    pub fn log(&self, name: &str) -> PathBuf {
        self.logs.join(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{resolved_dir, write};

    /// Anything at the top of the home outside `TOP` is someone else's.
    #[test]
    fn only_what_is_outside_top_is_foreign() {
        let home = resolved_dir("layout-foreign");
        let layout = Layout::new(&home);
        write(&layout.db(), "");
        write(&home.join("signing/cert.pem"), "");
        write(&home.join(".DS_Store"), "");
        assert_eq!(layout.foreign(), ["signing"]);
    }
}
