//! Repositories the person names by their address: the one the steward's wiki is kept in sync with
//! (`remote`), and the ones they start a project from (`clone`).

use super::{NO_UPKEEP, command, complaint, read};
use crate::here;
use crate::lang::Lang;
use crate::process::{STOP_GRACE, StartAsync};
use crate::tr;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tokio::io::AsyncReadExt;

/// What an address is.
#[derive(Debug, PartialEq, Eq)]
pub enum Address {
    Https,
    /// An ssh address, and the https one the same host would serve it at.
    Ssh(String),
    /// A folder on this Mac: only where the tests let it.
    Local,
}

/// What `url` is, or why Janus does not go there: it is not https or ssh, or it carries a sign-in.
/// The reason never repeats the address, which may hold a password.
// @project-doc docs/operations/20261213-security_sources.md#project_clone
pub fn address(url: &str, local: bool, l: Lang) -> Result<Address> {
    let wrong = || {
        tr!(
            l,
            "只能用 https:// 或 SSH 的地址（git@主机:路径、ssh://主机/路径）",
            "Only https:// or SSH addresses work (git@host:path, ssh://host/path)"
        )
    };
    if url.is_empty()
        || url.starts_with('-')
        || url.contains("::")
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        bail!("{}", wrong());
    }
    // A folder: on Windows `C:\\x` would else be the host `C`.
    let folder = url.starts_with("file://") || Path::new(url).is_absolute();
    if folder {
        return if local { Ok(Address::Local) } else { bail!("{}", wrong()) };
    }
    if url.starts_with("http://") {
        bail!("{}", tr!(l, "要用 https://：http 不加密", "Use https://: http is not encrypted"));
    }
    // A password in the address would be kept in the settings and shown on the page: signing in
    // is this Mac's Git's.
    let signed = || {
        here!(
            l,
            "地址里不要带用户名和密码：登录用这台 Mac 上 Git 已有的",
            "Leave the user name and password out of the address: this Mac's Git signs in"
        )
    };
    if let Some(rest) = url.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or_default();
        if host.contains('@') {
            bail!("{}", signed());
        }
        return match !host.is_empty() && rest.contains('/') {
            true => Ok(Address::Https),
            false => bail!("{}", wrong()),
        };
    }
    let (host, path) = if let Some(rest) = url.strip_prefix("ssh://") {
        let (host, path) = rest.split_once('/').with_context(wrong)?;
        if host.rsplit_once('@').is_some_and(|(user, _)| user.contains(':')) {
            bail!("{}", signed());
        }
        let host = host.rsplit('@').next().unwrap_or(host);
        (host.split(':').next().unwrap_or(host).to_string(), path.to_string())
    } else if !url.contains("://") && url.split_once(':').is_some_and(|(h, _)| !h.contains('/')) {
        let (host, path) = url.split_once(':').with_context(wrong)?;
        (host.rsplit('@').next().unwrap_or(host).to_string(), path.trim_start_matches('/').to_string())
    } else {
        bail!("{}", wrong());
    };
    // ssh would read a host that starts with `-` as an option.
    if host.is_empty() || host.starts_with('-') || path.is_empty() {
        bail!("{}", wrong());
    }
    Ok(Address::Ssh(format!("https://{host}/{}", path.trim_start_matches('~'))))
}

/// What the repository at `url` is called: the folder `git clone` would make for it.
pub fn repo_name(url: &str) -> &str {
    let last = url
        .trim_end_matches(std::path::is_separator)
        .rsplit(|c| c == ':' || std::path::is_separator(c))
        .next()
        .unwrap_or_default();
    last.strip_suffix(".git").unwrap_or(last)
}

/// How `remote` reaches a repository the person named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// With this Mac's own sign-ins (its SSH keys, the passwords the keychain keeps for Git), and no
    /// question where there is none.
    Signed,
    /// The same, for something the person asked for just now: where Git has a window to sign in with (Git
    /// Credential Manager's, on Windows), it may open it.
    Asked,
    /// With none: no setting of the person's, no helper that hands over a password. What answers
    /// then answers anyone.
    Anonymous,
}

/// `git` in `cwd` as it goes to a repository the person named: over https and ssh only (and a
/// folder on this Mac when `local` lets it, for tests), whatever their settings or the environment
/// allow, so neither an address, one rewritten by `url.<base>.insteadOf`, nor a redirect can run a
/// program (`ext::`) or read another folder; with the repository's hooks off; and ssh never stops
/// to ask on a terminal (unless the person set their own ssh command).
fn reaching(cwd: &Path, reach: Reach, local: bool) -> Command {
    let mut cmd = command(cwd);
    cmd.args(NO_UPKEEP).args(["-c", "core.hooksPath=/dev/null"]);
    cmd.env("GIT_ALLOW_PROTOCOL", if local { "https:ssh:file" } else { "https:ssh" });
    match reach {
        Reach::Signed | Reach::Asked => {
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
    cmd
}

/// What git said went wrong, on one line, without a sign-in an address in it may carry.
fn on_one_line(out: &std::process::Output) -> String {
    let err = complaint(out);
    let line = err.lines().collect::<Vec<_>>().join(" ");
    crate::text::clip(&without_sign_ins(&line), 400)
}

/// `text` with the user and password taken out of every address in it. The person's Git settings
/// may write a token into an address Janus was given without one, and git repeats it.
fn without_sign_ins(text: &str) -> String {
    let mut parts = text.split("://");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push_str("://");
        let host = part.split(|c: char| c == '/' || c.is_whitespace() || "'\"".contains(c)).next().unwrap_or_default();
        out.push_str(&part[host.rfind('@').map_or(0, |at| at + 1)..]);
    }
    out
}

/// Talking to the remote the person gave the steward's wiki (`cwd`), as `reaching` does. It gives
/// up after `limit`. A failure gives what git said, on one line.
// @project-doc docs/operations/20261206-security_steward.md#steward_wiki_remote
pub async fn remote(cwd: &Path, args: &[&str], limit: Duration, reach: Reach, local: bool) -> Result<String> {
    let mut cmd = reaching(cwd, reach, local);
    let mut limit = limit;
    if reach == Reach::Asked {
        limit = limit.max(crate::sys::SIGN_IN_TIME);
    } else {
        // Its window would open again at every try once a sign-in ran out: nobody asked for one that
        // runs by the clock.
        cmd.env("GCM_INTERACTIVE", "never");
    }
    cmd.args(args).env("GIT_LFS_SKIP_SMUDGE", "1");
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    let (child, family) = cmd.start_family().context("运行 git 失败")?;
    let mut ended = std::pin::pin!(child.wait_with_output());
    let Ok(out) = tokio::time::timeout(limit, &mut ended).await else {
        // Ending it also ends what it started: the ssh or https helper, the window to sign in with.
        family.stop();
        let _ = tokio::time::timeout(2 * STOP_GRACE, ended).await;
        bail!("连接仓库超时");
    };
    let out = out?;
    if !out.status.success() {
        bail!("{}", on_one_line(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Why `clone` did not finish.
#[derive(Debug)]
pub enum CloneError {
    /// It took longer than it may.
    TimedOut,
    /// It was told to stop.
    Stopped,
    /// What git, or starting it, said.
    Said(String),
}

/// Clone all of the repository at `url` (one `address` takes) into `dir`, an empty folder, with this
/// Mac's own sign-ins, until `limit` passes or `stop` is ready. Its submodules, which are other
/// addresses, are left out. When this returns, git has ended; one ended early leaves `dir` empty, and what one
/// that failed left there is the caller's to remove.
pub async fn clone(
    url: &str,
    dir: &Path,
    limit: Duration,
    local: bool,
    stop: impl Future<Output = ()>,
) -> std::result::Result<(), CloneError> {
    let said = |e: std::io::Error| CloneError::Said(e.to_string());
    let mut cmd = reaching(dir, Reach::Signed, local);
    cmd.args(["clone", "--quiet", "--no-recurse-submodules", "--", url, "."]);
    // A repository `dir` happens to be in has no say in this.
    if let Some(parent) = dir.parent() {
        cmd.env("GIT_CEILING_DIRECTORIES", parent);
    }
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    // Ending it also ends the ssh or https helper it started.
    let (mut child, family) = cmd.start_family().map_err(said)?;
    let mut pipe = child.stderr.take();
    let mut stderr = vec![];
    let ended = {
        let work = async {
            if let Some(pipe) = &mut pipe {
                pipe.read_to_end(&mut stderr).await?;
            }
            child.wait().await
        };
        tokio::select! {
            status = work => Ok(status),
            () = tokio::time::sleep(limit) => Err(CloneError::TimedOut),
            () = stop => Err(CloneError::Stopped),
        }
    };
    match ended {
        Ok(status) => {
            let status = status.map_err(said)?;
            if status.success() {
                return Ok(());
            }
            Err(CloneError::Said(on_one_line(&std::process::Output { status, stdout: vec![], stderr })))
        }
        Err(why) => {
            family.stop();
            let _ = child.wait().await;
            // Asked to end, git takes away what it had made; Windows cannot ask. What stays all the same is the
            // caller's to find: why the clone ended says more than this would.
            let _ = empty(dir);
            Err(why)
        }
    }
}

/// Remove what is in folder `dir`.
fn empty(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let folder = entry.file_type()?.is_dir();
        if folder { crate::sys::remove_dir_all(entry.path())? } else { crate::sys::remove_file(entry.path())? }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::git;

    #[test]
    fn only_https_and_ssh_addresses_are_taken() {
        let l = Lang::Zh;
        let open = "https://git.example.com/me/wiki.git";
        assert_eq!(address(open, false, l).unwrap(), Address::Https);
        let taken = ["git@git.example.com:me/wiki.git", "ssh://git@git.example.com:2222/me/wiki.git"];
        for ssh in taken {
            assert_eq!(address(ssh, false, l).unwrap(), Address::Ssh(open.into()));
        }
        let local = crate::testkit::system::whole("/tmp/wiki.git");
        for wrong in [
            "",
            "http://git.example.com/me/wiki.git",
            "ext::sh -c touch% /tmp/x",
            "-uhelp",
            "file:///tmp/wiki.git",
            &local,
            "../wiki.git",
            "https://",
            "git@host:",
            "a b",
            "ext::x",
            "ssh://-oProxyCommand=touch/x",
            "git@-oProxyCommand=touch:x",
            "https://me:token@git.example.com/me/wiki.git",
            "https://token@git.example.com/me/wiki.git",
            "ssh://me:secret@git.example.com/me/wiki.git",
        ] {
            let why = address(wrong, false, l).expect_err(wrong).to_string();
            assert!(!why.contains("token") && !why.contains("secret"), "{why}");
        }
        assert_eq!(address(&local, true, l).unwrap(), Address::Local);
    }

    #[test]
    fn a_repository_is_called_what_git_would_call_its_folder() {
        for (url, name) in [
            ("https://github.com/o/calc.git", "calc"),
            ("https://github.com/o/calc/", "calc"),
            ("git@host:calc.git", "calc"),
            ("ssh://git@host/~me/my.app", "my.app"),
            ("git@host:.git", ""),
        ] {
            assert_eq!(repo_name(url), name, "{url}");
        }
    }

    #[test]
    fn what_git_said_carries_no_sign_in() {
        assert_eq!(
            without_sign_ins("fatal: could not read Password for 'https://tok@en@host': see https://a/b@c"),
            "fatal: could not read Password for 'https://host': see https://a/b@c"
        );
    }

    /// A clone has the whole history, runs no hook and leaves the submodules; a local folder is only
    /// for tests; what is not there is said in git's words.
    #[tokio::test]
    async fn a_clone_is_whole_and_runs_nothing() {
        let dir = crate::testkit::resolved_dir("git-clone");
        let of = dir.join("of");
        std::fs::create_dir(&of).unwrap();
        git(&of, &["init", "-q"]);
        for text in ["a", "b"] {
            crate::testkit::write(&of.join("a.txt"), text);
            git(&of, &["add", "a.txt"]);
            git(&of, &["commit", "-qm", text]);
        }
        let url = format!("file://{}", of.display());
        let into = |name: &str| {
            let to = dir.join(name);
            std::fs::create_dir(&to).unwrap();
            to
        };
        let limit = Duration::from_secs(30);
        let to = into("to");
        clone(&url, &to, limit, true, std::future::pending()).await.unwrap();
        assert_eq!(git(&to, &["rev-list", "--count", "HEAD"]).trim(), "2");
        assert_eq!(std::fs::read_to_string(to.join("a.txt")).unwrap(), "b");

        let refused = clone(&url, &into("refused"), limit, false, std::future::pending()).await;
        assert!(matches!(&refused, Err(CloneError::Said(why)) if why.contains("not allowed")), "{refused:?}");
        let missing = clone("file:///nowhere/x.git", &into("missing"), limit, true, std::future::pending()).await;
        assert!(matches!(&missing, Err(CloneError::Said(_))), "{missing:?}");
    }

    /// A server that never answers holds a clone only as long as it may take, or until it is told to
    /// stop.
    #[tokio::test]
    async fn a_clone_that_hangs_is_ended() {
        let dir = crate::testkit::resolved_dir("git-clone-hangs");
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/x.git", silent.local_addr().unwrap());
        let started = std::time::Instant::now();
        let late = clone(&url, &dir, Duration::from_millis(300), false, std::future::pending()).await;
        assert!(matches!(late, Err(CloneError::TimedOut)), "{late:?}");
        let stop = tokio::time::sleep(Duration::from_millis(300));
        let stopped = clone(&url, &dir, Duration::from_secs(60), false, stop).await;
        assert!(matches!(stopped, Err(CloneError::Stopped)), "{stopped:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing is left of either");
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    /// What a try started goes with it when its time is over: a window to sign in with, a helper.
    #[tokio::test]
    async fn nothing_of_a_try_that_took_too_long_stays() {
        let dir = crate::testkit::resolved_dir("git-remote-late");
        git(&dir, &["init", "-q"]);
        let pid = dir.join("pid");
        let program = dir.join("helper.py");
        crate::testkit::write(
            &program,
            "import os, sys, time\nopen(sys.argv[1], 'w').write(str(os.getpid()))\ntime.sleep(600)\n",
        );
        let shown = |p: &Path| p.display().to_string().replace('\\', "/");
        git(&dir, &["config", "core.sshCommand", &format!("python3 '{}' '{}'", shown(&program), shown(&pid))]);
        let started = std::time::Instant::now();
        let late = remote(&dir, &["ls-remote", "git@h:x.git"], Duration::from_secs(3), Reach::Signed, false).await;
        assert!(late.unwrap_err().to_string().contains("超时"));
        assert!(started.elapsed() < Duration::from_secs(20));
        let pid = std::fs::read_to_string(&pid).unwrap().parse().unwrap();
        // The system takes a moment to put an ended process away; the helper alone would go on for longer.
        crate::testkit::until("the helper ended", || !crate::process::is_running(pid)).await;
    }
}
