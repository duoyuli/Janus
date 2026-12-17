//! Every `git` Janus runs goes through here: queries against a working directory it shares with
//! running agents (`read_only`, `output`, `read`, `query`), writes to a run's worktree and the
//! person's repository (`write`), and fetches into Janus home (`fetch`). All of them start from
//! `command`, which keeps the environment Janus was started in out of them.

use anyhow::{Context, Result, bail};
use std::path::Path;

mod new_files;
pub use new_files::new_file_diffs;
use std::process::Command;
use std::time::Duration;

/// A `git` command for a read-only query in `cwd`. Agents in the shared working directory may be
/// running git (commit, merge) at the same moment, so a probe must not take `index.lock`:
/// `GIT_OPTIONAL_LOCKS=0` stops `git status` and friends from refreshing the index. Older git
/// ignores the variable. The variable covers `status`, but porcelain `git diff` refreshes the
/// index regardless: compare against HEAD with the plumbing `git diff-index`, which never does.
/// See docs/research/20261112-multi_agent_collaboration.md (P0).
pub fn read_only(cwd: &Path, args: &[&str]) -> Command {
    let mut cmd = command(cwd);
    cmd.args(args).env("GIT_OPTIONAL_LOCKS", "0");
    cmd
}

/// A read-only query fed `input` on stdin, with what it printed (on stdout and stderr) and its
/// status; `None` when git
/// could not run or take the input. The input is written from another thread while the answer
/// is read here: git answers as it reads (`check-ignore`, `hash-object --stdin-paths`), so with a
/// long input both pipes would fill and neither side would move (AT-01).
pub fn read_with_input(cwd: &Path, args: &[&str], input: Vec<u8>) -> Option<std::process::Output> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child =
        read_only(cwd, args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output().ok()?;
    writer.join().ok()?.ok()?;
    Some(out)
}

/// What a read-only query printed, whatever its exit status (`diff --no-index` exits 1 when the
/// files differ); empty when git could not run.
pub fn output(cwd: &Path, args: &[&str]) -> String {
    read_only(cwd, args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// A read-only query limited to `scope` (paths taken literally, not as patterns); all of the
/// working tree when `scope` is empty.
pub fn scoped_output(cwd: &Path, args: &[&str], scope: &[String]) -> String {
    let mut all: Vec<&str> = vec!["--literal-pathspecs"];
    all.extend(args);
    if !scope.is_empty() {
        all.push("--");
        all.extend(scope.iter().map(String::as_str));
    }
    output(cwd, &all)
}

/// A read-only query that has to succeed to mean anything; `None` when git fails.
pub fn read(cwd: &Path, args: &[&str]) -> Option<String> {
    read_bytes(cwd, args).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// `read` for output taken as it is (a file's contents from `git show`).
pub fn read_bytes(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = read_only(cwd, args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// A read-only query off the async runtime's threads; a failure carries git's own message.
pub async fn query(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = tokio::process::Command::from(read_only(cwd, args)).output().await?;
    answer(args, out)
}

/// `query` for a caller that waits for git where it is: `read` whose failure is an error that
/// says what git said.
pub fn query_here(cwd: &Path, args: &[&str]) -> Result<String> {
    answer(args, read_only(cwd, args).output().context("运行 git 失败")?)
}

/// What git printed, or an error with what it said when it failed.
fn answer(args: &[&str], out: std::process::Output) -> Result<String> {
    if !out.status.success() {
        bail!("git {}：{}", args.join(" "), complaint(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A Git repository's branch and how many of its files have changes not committed.
pub struct GitState {
    pub branch: String,
    pub dirty: usize,
}

/// Folder `path`'s Git state; `None` outside a Git repository.
pub async fn state(path: &Path) -> Option<GitState> {
    let branch = query(path, &["rev-parse", "--abbrev-ref", "HEAD"]).await.ok()?.trim().to_string();
    let dirty = query(path, &["status", "--porcelain"]).await.map(|s| s.lines().count()).unwrap_or(0);
    Some(GitState { branch, dirty })
}

/// `git` writing in `dir`, with the repository's hooks switched off: they are code in the
/// repository (an agent may have written them) and would run on checkouts, commits, rebases and
/// merges. The identity is the repository's or the person's own.
pub fn write(dir: &Path, args: &[&str]) -> Result<String> {
    answer(args, command(dir).args(["-c", "core.hooksPath=/dev/null"]).args(args).output().context("运行 git 失败")?)
}

/// What git wrote to stderr, without its progress meters: git draws them there even when it is
/// not a terminal (`Updating files: 31% (7311/23581)`, each step after a `\r`), and a large
/// checkout fills thousands of lines with them, ahead of the `fatal:` that says what went wrong.
/// Each line keeps what was drawn last; blank lines go.
fn said(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines = text.lines().filter_map(|l| l.split('\r').map(str::trim).rfind(|s| !s.is_empty()));
    lines.collect::<Vec<_>>().join("\n")
}

/// Why a git that failed failed: what it said (`said`), or how it ended when it said nothing
/// (killed by a signal, or an exit status alone), so a failure never reads as an empty message.
pub fn complaint(out: &std::process::Output) -> String {
    match said(&out.stderr) {
        s if s.is_empty() => out.status.to_string(),
        s => s,
    }
}

/// For a repository Janus keeps in its home (the steward's wiki): the upkeep git starts after a
/// commit or merge (`git maintenance run --auto`, repacking once enough objects are loose) runs
/// within that command instead of on in the background. In the background it repacks while the
/// next commit is being written and can lose that commit's objects (`fatal: could not parse
/// HEAD`); nobody else upkeeps these repositories, so it stays on.
pub const IN_HOME: [&str; 4] = ["-c", "maintenance.autoDetach=false", "-c", "gc.autoDetach=false"];

/// No upkeep at all after the command: for a fetch, which has a time limit that upkeep in the
/// foreground would eat into (and a killed repack leaves its files behind), while in the
/// background it would race the commit or merge that follows. The commits upkeep instead
/// (`IN_HOME`); tests' git, which commits in bursts, has none.
pub const NO_UPKEEP: [&str; 4] = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];

/// `write`, with the commit's author and committer named here instead of taken from the
/// repository or the person's settings, and nothing signed: for a repository Janus keeps in its
/// home (the steward's wiki), where who wrote each line is what the history is for.
pub fn write_as(dir: &Path, args: &[&str], name: &str, email: &str) -> Result<String> {
    let out = command(dir)
        .args(IN_HOME)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false", "-c", "core.quotepath=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email)
        .env("GIT_COMMITTER_NAME", name)
        .env("GIT_COMMITTER_EMAIL", email)
        .output()
        .context("运行 git 失败")?;
    answer(args, out)
}

/// Talking to a remote for a folder in Janus home (the library's Git sources): cloning, asking for
/// a ref. Large files are not downloaded, and it gives up after `limit`. A failure gives git's
/// last line of complaint.
pub async fn fetch(cwd: &Path, args: &[&str], limit: Duration) -> Result<String> {
    let mut cmd = command(cwd);
    cmd.args(NO_UPKEEP);
    let out = talk(cmd, args, limit).await.context("拉取仓库超时")?;
    if !out.status.success() {
        let err = complaint(&out);
        let line = err.lines().next_back().unwrap_or("").to_string();
        bail!("git {}：{line}", args.first().unwrap_or(&""));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `cmd` with `args`, large files left on the remote, stopped once `limit` passes (an error then).
async fn talk(cmd: Command, args: &[&str], limit: Duration) -> Result<std::process::Output> {
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.args(args).env("GIT_LFS_SKIP_SMUDGE", "1").kill_on_drop(true);
    Ok(tokio::time::timeout(limit, cmd.output()).await??)
}

/// How `remote` reaches a repository the person named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// With this Mac's own sign-ins (its SSH keys, the passwords the keychain keeps for Git).
    Signed,
    /// With none: no setting of the person's, no helper that hands over a password. What answers
    /// then answers anyone.
    Anonymous,
}

/// Talking to the remote the person gave the steward's wiki (`cwd`): over https and ssh only (and
/// a folder on this Mac when `local` lets it, for tests), so a URL cannot run a program (`ext::`)
/// or read another folder; with the repository's hooks off; ssh never stops to ask on a terminal
/// (unless the person set their own ssh command); and it gives up after `limit`. A failure gives
/// what git said, on one line.
// @project-doc docs/operations/20261206-security_steward.md#steward_wiki_remote
pub async fn remote(cwd: &Path, args: &[&str], limit: Duration, reach: Reach, local: bool) -> Result<String> {
    let mut cmd = command(cwd);
    cmd.args(NO_UPKEEP).args(["-c", "core.hooksPath=/dev/null", "-c", "protocol.allow=never"]);
    cmd.args(["-c", "protocol.https.allow=always", "-c", "protocol.ssh.allow=always"]);
    if local {
        cmd.args(["-c", "protocol.file.allow=always"]);
    }
    match reach {
        Reach::Signed => {
            let own_ssh = read(cwd, &["config", "--get", "core.sshCommand"]).is_some_and(|s| !s.trim().is_empty());
            if std::env::var_os("GIT_SSH_COMMAND").is_none() && !own_ssh {
                cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
            }
        }
        Reach::Anonymous => {
            cmd.args(["-c", "credential.helper="])
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_ASKPASS", "/usr/bin/false")
                .env("SSH_ASKPASS", "/usr/bin/false");
        }
    }
    let out = talk(cmd, args, limit).await.context("连接仓库超时")?;
    if !out.status.success() {
        let err = complaint(&out);
        let lines: Vec<&str> = err.lines().collect();
        bail!("{}", crate::base::text::clip(&lines.join(" "), 400));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// What the files of a working tree were at one moment, read without writing anything to the
/// repository: the commit checked out, and a hash of every file that differs from it or is not
/// tracked (modified, deleted, untracked; ignored files are left out). Two equal states mean the
/// same files, so a check made on one still holds on the other.
// @project-doc docs/domains/20261031-goal_mode.md#evidence_reuse
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FilesState {
    pub head: String,
    pub files: std::collections::BTreeMap<String, String>,
}

/// Past this many changed files the state is not taken: hashing them all on every result would
/// cost more than the reruns it saves.
const STATE_FILES: usize = 2000;

/// A hash of what file `path` holds; `None` when it cannot be read.
pub fn file_hash(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    std::fs::read(path).ok().map(|bytes| crate::base::util::hex(&Sha256::digest(&bytes)))
}

impl FilesState {
    /// The state of `cwd` now; `None` when it is not a Git working tree or changes too many files.
    pub fn of(cwd: &Path) -> Option<FilesState> {
        let head = read(cwd, &["rev-parse", "HEAD"])?.trim().to_string();
        let listed = read(cwd, &["ls-files", "-z", "--modified", "--deleted", "--others", "--exclude-standard"])?;
        let paths: std::collections::BTreeSet<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
        if paths.len() > STATE_FILES {
            return None;
        }
        let files = paths
            .into_iter()
            .map(|p| {
                let hash = file_hash(&cwd.join(p)).unwrap_or_else(|| "deleted".to_string());
                (p.to_string(), hash)
            })
            .collect();
        Some(FilesState { head, files })
    }

    /// The files that are not the same as in `earlier`, by path. A different commit is named by
    /// the caller; the paths it changed are not listed here.
    pub fn changed_since(&self, earlier: &FilesState) -> Vec<String> {
        let mut paths: Vec<String> = self
            .files
            .iter()
            .filter(|(p, h)| earlier.files.get(*p) != Some(*h))
            .map(|(p, _)| p.clone())
            .chain(earlier.files.keys().filter(|p| !self.files.contains_key(*p)).cloned())
            .collect();
        paths.sort();
        paths.dedup();
        paths
    }
}

/// What could point git at another repository than `cwd`, or add settings to it, when Janus was
/// itself started from git (a hook, an editor's terminal): never passed on.
const INHERITED: [&str; 10] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
];

/// `git` on a directory the person or an agent owns (`cwd`), apart from the environment Janus was
/// started in: variables that point it elsewhere are dropped, it never waits for an answer on a
/// terminal, and the repository's file-system monitor, a program it would run, stays off.
// @project-doc docs/operations/20261031-security.md#workdir_access
pub fn command(cwd: &Path) -> Command {
    let mut cmd = Command::new("git");
    for name in INHERITED {
        cmd.env_remove(name);
    }
    cmd.args(["-c", "core.fsmonitor=false"])
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null());
    cmd
}

/// Tell the repository its worktree moved to `path` (a data upgrade moved Janus home's folders).
/// It only rewrites the two links between them; when the repository is gone there is nothing to
/// tell. Done again at every start for a worktree git cannot read (`heal_worktree`).
pub fn repair_worktree(repo: &Path, path: &Path) {
    if let Err(err) = write(repo, &["worktree", "repair", &path.to_string_lossy()]) {
        crate::base::config::log(format!(
            "could not tell {} its worktree moved to {}: {err:#}",
            repo.display(),
            path.display()
        ));
    }
}

/// Repair a worktree that git cannot read although its repository is there (a move of Janus home
/// whose repair failed then).
pub fn heal_worktree(repo: &Path, path: &Path) {
    if repo.is_dir() && path.is_dir() && read(path, &["rev-parse", "--git-dir"]).is_none() {
        repair_worktree(repo, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Janus started from inside another repository's git (a hook) does not carry that over.
    #[test]
    fn git_does_not_inherit_where_janus_was_started() {
        let cmd = command(Path::new("/tmp"));
        let envs: Vec<_> = cmd.get_envs().collect();
        for name in INHERITED {
            assert!(envs.iter().any(|(k, v)| *k == name && v.is_none()), "{name} is passed on");
        }
        assert!(envs.iter().any(|(k, v)| *k == "GIT_TERMINAL_PROMPT" && *v == Some("0".as_ref())));
        assert!(cmd.get_args().any(|a| a == "core.fsmonitor=false"));
    }
    /// A failed checkout's progress meters do not bury what went wrong.
    #[test]
    fn what_git_said_leaves_out_its_progress() {
        let raw = "Preparing worktree (detached HEAD 4baa8263)\nUpdating files:   0% (215/23581)\rUpdating files:   1% (236/23581)\rerror: unable to create file a.pdf: No space left on device\n\nUpdating files:  31% (7311/23581)\r\nfatal: cannot create directory at 'b': No space left on device\n";
        assert_eq!(
            said(raw.as_bytes()),
            "Preparing worktree (detached HEAD 4baa8263)\nerror: unable to create file a.pdf: No space left on device\nUpdating files:  31% (7311/23581)\nfatal: cannot create directory at 'b': No space left on device"
        );
    }

    /// A git that fails without a word says how it ended instead of nothing, through every entry
    /// that reports a failure.
    #[test]
    fn a_silent_failure_says_how_git_ended() {
        let dir = repo("silent");
        let quiet = ["-c", "alias.quiet=!exit 3", "quiet"];
        for err in [write(&dir, &quiet).unwrap_err(), query_here(&dir, &quiet).unwrap_err()] {
            assert_eq!(format!("{err:#}"), "git -c alias.quiet=!exit 3 quiet：exit status: 3");
        }
        // A command that reads all its input before it fails: one that fails first (an unknown
        // flag) may exit before the input is written, and the write then breaks (seen on Linux).
        let said = read_with_input(&dir, &["mktag"], b"x".to_vec()).unwrap();
        assert!(!said.status.success() && String::from_utf8_lossy(&said.stderr).contains("fsck"), "its stderr is kept");
    }

    use std::path::PathBuf;

    fn repo(name: &str) -> PathBuf {
        let dir = crate::base::scratch::dir(&format!("git-{name}"));
        let git = |args: &[&str]| crate::base::testkit::git(&dir, args);
        git(&["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "init"]);
        dir
    }

    /// Rewrite a tracked file with the same content, so its stat no longer matches the index
    /// and a plain `git status` would refresh (rewrite) the index.
    fn stale_stat(dir: &Path) {
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    }

    fn out(mut cmd: Command) -> String {
        String::from_utf8(cmd.output().unwrap().stdout).unwrap()
    }

    /// A file git cannot show is not taken for an empty one: putting it back must not write nothing.
    #[test]
    fn a_failed_show_reads_as_nothing_not_as_an_empty_file() {
        let dir = repo("show");
        assert_eq!(read_bytes(&dir, &["show", "HEAD:a.txt"]).as_deref(), Some(&b"a\n"[..]));
        assert_eq!(read_bytes(&dir, &["show", "HEAD:missing.txt"]), None);
    }

    /// An input longer than both pipes hold is taken while the answer is read (AT-01): with
    /// 20,000 ignored paths git's answer alone is far over a pipe's 64 KB.
    #[test]
    fn a_long_input_is_written_while_the_answer_is_read() {
        let dir = repo("input");
        std::fs::write(dir.join(".gitignore"), "ignored-*\n").unwrap();
        let paths: Vec<String> = (0..20_000).map(|i| format!("ignored-{i:05}.txt")).collect();
        let out = read_with_input(&dir, &["check-ignore", "-z", "--stdin"], paths.join("\0").into_bytes()).unwrap();
        assert_eq!(out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()).count(), paths.len());
    }

    #[test]
    fn status_probe_leaves_the_index_alone_and_reports_the_same() {
        let dir = repo("status");
        std::fs::write(dir.join("new.txt"), "n\n").unwrap();
        stale_stat(&dir);
        let index = || std::fs::read(dir.join(".git/index")).unwrap();
        let before = index();

        let probed = out(read_only(&dir, &["status", "--porcelain"]));
        assert_eq!(index(), before, "a read-only probe rewrote the index");

        // The same query without the variable refreshes the index, which is what the probe avoids,
        // and reports the same thing.
        let mut plain = Command::new("git");
        plain.args(["status", "--porcelain"]).current_dir(&dir);
        assert_eq!(out(plain), probed);
        assert_ne!(index(), before, "plain git status did not refresh the index; the test proves nothing");
        assert_eq!(probed, "?? new.txt\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The diff Janus records for a subtask: `diff-index` against HEAD leaves the index alone and
    /// shows the same change `git diff HEAD` does, while `git diff` rewrites the index even
    /// through the probe.
    #[test]
    fn diff_probe_uses_diff_index_which_leaves_the_index_alone() {
        let dir = repo("diff");
        let index = || std::fs::read(dir.join(".git/index")).unwrap();
        // Only the stat changed: no diff, and the index stays as it was.
        stale_stat(&dir);
        let before = index();
        assert_eq!(out(read_only(&dir, &["diff-index", "-p", "HEAD"])), "");
        assert_eq!(out(read_only(&dir, &["diff-index", "--shortstat", "HEAD"])), "");
        assert_eq!(index(), before, "diff-index rewrote the index");
        // A real change shows up as `git diff HEAD` would show it.
        std::fs::write(dir.join("a.txt"), "b\n").unwrap();
        let probed = out(read_only(&dir, &["diff-index", "-p", "HEAD"]));
        assert!(probed.contains("-a\n+b"), "{probed}");
        assert_eq!(index(), before, "diff-index rewrote the index");
        assert_eq!(out(read_only(&dir, &["diff", "HEAD"])), probed);
        // Back to the committed content with a newer stat: porcelain `git diff`, even through the
        // probe, rewrites the index to refresh it. This is why the probe uses `diff-index`.
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        stale_stat(&dir);
        let before = index();
        assert_eq!(out(read_only(&dir, &["diff", "HEAD"])), "");
        assert_ne!(index(), before, "porcelain diff left the index alone; the note above is wrong");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
