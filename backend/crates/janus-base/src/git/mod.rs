//! Every `git` Janus runs goes through here: queries against a working directory it shares with
//! running agents (`read_only`, `output`, `read`, `query`), writes to a run's worktree and the
//! person's repository (`write`), fetches into Janus home (`fetch`), and what goes to a repository the
//! person names (`remote`, `clone`). All of them start from
//! `command`, which keeps the environment Janus was started in out of them.

use crate::paths::Written;
use crate::process::{Start, StartAsync};
use crate::sys::decoded;
use anyhow::{Context, Result, bail};
use std::path::Path;

mod apart;
mod new_files;
mod remote;
pub use apart::{Scratch, commit_apart, commit_tree_apart, tree_apart};
pub use new_files::{new_file_diffs, quoted, unquoted};
pub use remote::{Address, CloneError, Reach, address, clone, remote, repo_name};
use std::process::Command;
use std::time::Duration;

/// A `git` command for a read-only query in `cwd`. Agents in the shared working directory may be
/// running git (commit, merge) at the same moment, so a probe must not take `index.lock`:
/// `GIT_OPTIONAL_LOCKS=0` stops `git status` and friends from refreshing the index. Older git
/// ignores the variable. The variable covers `status`, but porcelain `git diff` refreshes the
/// index regardless: compare against HEAD with the plumbing `git diff-index`, which never does.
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
        read_only(cwd, args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).start().ok()?;
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output().ok()?;
    writer.join().ok()?.ok()?;
    Some(out)
}

/// What a read-only query printed, whatever its exit status (`diff --no-index` exits 1 when the
/// files differ); empty when git could not run.
pub fn output(cwd: &Path, args: &[&str]) -> String {
    read_only(cwd, args).start_output().map(|o| decoded(&o.stdout)).unwrap_or_default()
}

/// A read-only query limited to `scope` (paths taken literally, not as patterns); all of the
/// working tree when `scope` is empty.
pub fn scoped_output(cwd: &Path, args: &[&str], scope: &[String]) -> String {
    output(cwd, &scoped(args, scope))
}

fn scoped<'a>(args: &[&'a str], scope: &'a [String]) -> Vec<&'a str> {
    let mut all: Vec<&str> = vec!["--literal-pathspecs"];
    all.extend(args);
    if !scope.is_empty() {
        all.push("--");
        all.extend(scope.iter().map(String::as_str));
    }
    all
}

/// The files a read-only query lists (`ls-files`, `diff --name-only`), each name as it is; `None`
/// when git fails. Read by lines, a name with a quote or a line break comes quoted and escaped,
/// and names no file: git is asked to end each with a NUL instead (`-z`).
pub fn files(cwd: &Path, args: &[&str]) -> Option<Vec<String>> {
    let mut all = args.to_vec();
    // After git's command, past the options before it (`--literal-pathspecs`).
    let command = all.iter().position(|a| !a.starts_with('-'))?;
    all.insert(command + 1, "-z");
    read(cwd, &all).map(|out| names(&out))
}

/// `files` limited to `scope`, as `scoped_output`.
pub fn scoped_files(cwd: &Path, args: &[&str], scope: &[String]) -> Option<Vec<String>> {
    files(cwd, &scoped(args, scope))
}

/// One commit of `git log -z --name-only`: what its `--format` printed, and the files after it.
pub fn log_entry(entry: &str) -> (&str, Vec<String>) {
    let (said, listed) = entry.split_once('\0').unwrap_or((entry, ""));
    (said, names(listed.strip_prefix('\n').unwrap_or(listed)))
}

/// What `out`, printed with `-z`, lists.
pub fn names(out: &str) -> Vec<String> {
    out.split('\0').filter(|f| !f.is_empty()).map(str::to_owned).collect()
}

/// A read-only query that has to succeed to mean anything; `None` when git fails.
pub fn read(cwd: &Path, args: &[&str]) -> Option<String> {
    read_bytes(cwd, args).map(|b| decoded(&b))
}

/// `read` for output taken as it is (a file's contents from `git show`).
pub fn read_bytes(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = read_only(cwd, args).start_output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// A read-only query off the async runtime's threads; a failure carries git's own message.
pub async fn query(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = tokio::process::Command::from(read_only(cwd, args)).start_output().await?;
    answer(args, out)
}

/// `query` for a caller that waits for git where it is: `read` whose failure is an error that
/// says what git said.
pub fn query_here(cwd: &Path, args: &[&str]) -> Result<String> {
    answer(args, read_only(cwd, args).start_output().context("运行 git 失败")?)
}

/// What git printed, or an error with what it said when it failed.
fn answer(args: &[&str], out: std::process::Output) -> Result<String> {
    if !out.status.success() {
        bail!("git {}：{}", args.join(" "), complaint(&out));
    }
    Ok(decoded(&out.stdout))
}

/// A Git repository's branch and which of its files have changes not committed.
pub struct GitState {
    pub branch: String,
    pub changed: Vec<String>,
}

/// The files `git status --porcelain -z` names in `out`, those a rename or copy came from too.
pub fn status_files(out: &str) -> Vec<String> {
    let mut files = vec![];
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    while let Some(e) = entries.next() {
        files.extend(e.get(3..).map(str::to_owned));
        // A rename or copy names where it came from next: both are changed.
        if matches!(e.as_bytes().first(), Some(b'R' | b'C')) {
            files.extend(entries.next().map(str::to_owned));
        }
    }
    files
}

/// Whether git would find a repository from `dir` up, by looking for its `.git`: no git is run in a
/// folder that has none, only to fail there.
pub fn in_repo(dir: &Path) -> bool {
    use crate::sys::RealPath;
    let real = dir.real_path().unwrap_or_else(|_| dir.to_path_buf());
    real.ancestors().any(|up| up.join(".git").exists())
}

/// Where Claude Code keeps what the person answered "don't ask again" to, in the main checkout also when
/// it works in a worktree. Untracked, it is no work of anybody's: it counts as no change and is
/// committed by nobody.
const AGENT_SETTINGS: &str = ".claude/settings.local.json";

/// Whether `path` names an Agent's own settings (`AGENT_SETTINGS`), in any folder.
pub fn agent_settings(path: &str) -> bool {
    path.strip_suffix(AGENT_SETTINGS).is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// The pathspec that leaves the Agents' own settings out.
pub fn no_agent_settings() -> String {
    format!(":(top,exclude,glob)**/{AGENT_SETTINGS}")
}

/// The two questions that tell the files changed and not committed (`status_files` of both): every
/// one but the Agents' own settings, and those where they are tracked. `untracked`: how those not
/// tracked are listed.
fn change_questions(untracked: &str) -> [Vec<String>; 2] {
    let ask = |untracked: &str, paths: &[String]| {
        let fixed = ["status", "--porcelain", "-z", untracked, "--"].map(str::to_owned);
        fixed.into_iter().chain(paths.iter().cloned()).collect()
    };
    [
        ask(untracked, &[":(top)".into(), no_agent_settings()]),
        ask("--untracked-files=no", &[format!(":(top,glob)**/{AGENT_SETTINGS}")]),
    ]
}

/// The files of the repository `dir` is in with changes not committed, those not tracked among them (a new
/// folder as one), but not an Agent's untracked settings (`AGENT_SETTINGS`); `None` when git
/// cannot tell.
pub fn changes(dir: &Path) -> Option<Vec<String>> {
    changed_files(dir, "--untracked-files=normal").ok()
}

/// `changes` with each file of a new folder by its name; a repository inside this one ends in `/`.
pub fn each_change(dir: &Path) -> Result<Vec<String>> {
    changed_files(dir, "--untracked-files=all")
}

fn changed_files(dir: &Path, untracked: &str) -> Result<Vec<String>> {
    let mut files = vec![];
    for args in change_questions(untracked) {
        files.extend(status_files(&query_here(dir, &args.iter().map(String::as_str).collect::<Vec<_>>())?));
    }
    Ok(files)
}

/// Folder `path`'s Git state; `None` outside a Git repository.
pub async fn state(path: &Path) -> Option<GitState> {
    if !in_repo(path) {
        return None;
    }
    let branch = query(path, &["rev-parse", "--abbrev-ref", "HEAD"]).await.ok()?.trim().to_string();
    let mut changed = vec![];
    for args in change_questions("--untracked-files=normal") {
        let said = query(path, &args.iter().map(String::as_str).collect::<Vec<_>>()).await;
        changed.extend(said.map(|s| status_files(&s)).unwrap_or_default());
    }
    Some(GitState { branch, changed })
}

/// `git` writing in `dir`, with the repository's hooks switched off: they are code in the
/// repository (an agent may have written them) and would run on checkouts, commits, rebases and
/// merges. The identity is the repository's or the person's own.
pub fn write(dir: &Path, args: &[&str]) -> Result<String> {
    answer(
        args,
        command(dir).args(["-c", "core.hooksPath=/dev/null"]).args(args).start_output().context("运行 git 失败")?,
    )
}

/// What git wrote to stderr, without its progress meters: git draws them there even when it is
/// not a terminal (`Updating files: 31% (7311/23581)`, each step after a `\r`), and a large
/// checkout fills thousands of lines with them, ahead of the `fatal:` that says what went wrong.
/// Each line keeps what was drawn last; blank lines go.
fn said(stderr: &[u8]) -> String {
    let text = decoded(stderr);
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
pub(crate) const NO_UPKEEP: [&str; 4] = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];

/// `write`, with the commit's author and committer named here instead of taken from the
/// repository or the person's settings, and nothing signed: for a repository Janus keeps in its
/// home (the steward's wiki), where who wrote each line is what the history is for, and for the
/// versions of a run's result Janus keeps for itself.
pub fn write_as(dir: &Path, args: &[&str], name: &str, email: &str) -> Result<String> {
    answer(args, by(dir, args, name, email).start_output().context("运行 git 失败")?)
}

/// The command `write_as` runs.
fn by(dir: &Path, args: &[&str], name: &str, email: &str) -> Command {
    let mut cmd = command(dir);
    cmd.args(IN_HOME)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email)
        .env("GIT_COMMITTER_NAME", name)
        .env("GIT_COMMITTER_EMAIL", email);
    cmd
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
    Ok(tokio::time::timeout(limit, cmd.start_output()).await??)
}

/// A hash of what file `path` holds; `None` when it cannot be read.
pub fn file_hash(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| hash(&bytes))
}

/// Whether file `path` holds what `file_hash` gave `was` for, whichever line endings each has: git writes
/// the same file with `\r\n` in one checkout and an agent with `\n` in another. `None` when it cannot be read.
pub fn holds(path: &Path, was: &str) -> Option<bool> {
    let bytes = std::fs::read(path).ok()?;
    let lf = with_lf(&bytes);
    let crlf = lf.split_inclusive(|b| *b == b'\n').flat_map(|line| match line.strip_suffix(b"\n") {
        Some(l) => [l, b"\r\n"],
        None => [line, b""],
    });
    Some(hash(&bytes) == was || hash(&lf) == was || hash(&crlf.collect::<Vec<_>>().concat()) == was)
}

fn hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    crate::util::hex(&Sha256::digest(bytes))
}

/// `body` with each `\r\n` as `\n`.
fn with_lf(body: &[u8]) -> Vec<u8> {
    let kept = |(i, b): (usize, &u8)| (*b != b'\r' || body.get(i + 1) != Some(&b'\n')).then_some(*b);
    body.iter().enumerate().filter_map(kept).collect()
}

/// Settings of a repository in Janus home, where Janus and agents read files as they are stored: git
/// writes them with the line endings they have in it, whatever the person set for their own.
pub const AS_STORED: [&str; 2] = ["core.autocrlf=false", "core.eol=lf"];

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
/// terminal, and the repository's file-system monitor, a program it would run, stays off. Names
/// outside ASCII (`预算.py`) are written as they are, not escaped (`"\351\242…"`); a list of names
/// is read with `files`.
// @project-doc docs/operations/20261031-security.md#workdir_access
pub fn command(cwd: &Path) -> Command {
    let mut cmd = Command::new("git");
    for name in INHERITED {
        cmd.env_remove(name);
    }
    cmd.args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
        .args(crate::sys::GIT_SETTINGS)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null());
    cmd
}

/// Tell the repository its worktree moved to `path` (a data upgrade moved Janus home's folders).
/// It only rewrites the two links between them; when the repository is gone there is nothing to
/// tell. Done again at every start for a worktree git cannot read (`heal_worktree`).
pub fn repair_worktree(repo: &Path, path: &Path) {
    if let Err(err) = write(repo, &["worktree", "repair", &path.written()]) {
        crate::config::log(format!(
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
            // Rust says 「exit status」 on one system and 「exit code」 on another.
            let said = format!("{err:#}");
            assert!(said.starts_with("git -c alias.quiet=!exit 3 quiet：exit ") && said.ends_with(": 3"), "{said}");
        }
        // A command that reads all its input before it fails: one that fails first (an unknown
        // flag) may exit before the input is written, and the write then breaks (seen on Linux).
        let said = read_with_input(&dir, &["mktag"], b"x".to_vec()).unwrap();
        assert!(!said.status.success() && String::from_utf8_lossy(&said.stderr).contains("fsck"), "its stderr is kept");
    }

    use std::path::PathBuf;

    fn repo(name: &str) -> PathBuf {
        let dir = crate::testkit::scratch::dir(&format!("git-{name}"));
        let git = |args: &[&str]| crate::testkit::git(&dir, args);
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
        String::from_utf8(cmd.start_output().unwrap().stdout).unwrap()
    }

    /// A file git cannot show is not taken for an empty one: putting it back must not write nothing.
    #[test]
    fn a_failed_show_reads_as_nothing_not_as_an_empty_file() {
        let dir = repo("show");
        assert_eq!(read_bytes(&dir, &["show", "HEAD:a.txt"]).as_deref(), Some(&b"a\n"[..]));
        assert_eq!(read_bytes(&dir, &["show", "HEAD:missing.txt"]), None);
    }

    /// Names come as they are, whatever is in them, from a list and from a log.
    #[test]
    fn listed_names_are_not_quoted() {
        let dir = repo("names");
        let odd = ["a b.txt", "q\"t.txt", "back\\slash.txt", "new\nline.txt", "\nfirst.txt", "tab\t.txt", "预算.py"]
            .map(crate::testkit::system::odd);
        for name in &odd {
            std::fs::write(dir.join(name), "x\n").unwrap();
        }
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        let all = sorted(odd.to_vec());
        let untracked = ["ls-files", "--others", "--exclude-standard"];
        assert_eq!(files(&dir, &untracked).map(sorted), Some(all.clone()));
        assert_eq!(scoped_files(&dir, &untracked, &["预算.py".into()]), Some(vec!["预算.py".to_string()]));
        assert_eq!(files(&dir, &["ls-files", "--no-such-option"]), None);

        crate::testkit::git(&dir, &["add", "-A"]);
        crate::testkit::git(&dir, &["commit", "-q", "-m", "odd"]);
        crate::testkit::git(&dir, &["commit", "-q", "--allow-empty", "-m", "empty"]);
        let log = output(&dir, &["log", "-z", "--name-only", "--format=%x1e%s"]);
        let entries: Vec<_> = log.split('\x1e').skip(1).map(log_entry).map(|(s, f)| (s, sorted(f))).collect();
        assert_eq!(entries, [("empty", vec![]), ("odd", all), ("init", vec!["a.txt".to_string()])]);
        std::fs::remove_dir_all(&dir).unwrap();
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
