//! `sys` on macOS, and on Linux as far as it is the same.

use super::Words;
use crate::lang::Lang;
use crate::paths::Written;
use crate::process::Start;
use std::fs::{File, Metadata, Permissions};
use std::io;
use std::net::{IpAddr, Ipv6Addr};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const HOME_VAR: &str = "HOME";
pub const TMP_VARS: &[&str] = &["TMPDIR"];
pub const PROGRAM_ENV: &[&str] = &[];
pub const NOT_IN_A_NAME: &str = "/";
pub const PROGRAM_SETTINGS: &[(&str, &str)] = &[];
pub const GIT_SETTINGS: &[&str] = &[];
/// The keychain is asked, and answers by itself.
pub const SIGN_IN_TIME: std::time::Duration = std::time::Duration::ZERO;
pub const SETTINGS_VARS: &[(&str, &str)] = &[
    ("XDG_CONFIG_HOME", ".config"),
    ("XDG_DATA_HOME", ".local/share"),
    ("XDG_STATE_HOME", ".local/state"),
    ("XDG_CACHE_HOME", ".cache"),
];
pub const NAMED_FILES: &[(&str, &str)] = &[];
pub const SCRIPT_SUFFIX: &str = "";

pub fn home_vars(home: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![(HOME_VAR, home.to_path_buf())]
}

pub fn is_systems_own(_: &str, _: &Metadata) -> bool {
    false
}

pub fn found(command: &str) -> PathBuf {
    command.into()
}

pub fn which(name: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("which").arg(name).start_output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().into())
}

pub fn npm(_: &str) -> std::process::Command {
    std::process::Command::new("npm")
}

pub fn is_in_use(_: &io::Error) -> bool {
    false
}

pub fn words(l: Lang) -> Words {
    Words {
        here: l.pick("在这台 Mac 上", "on this Mac"),
        trash: l.pick("废纸篓", "Trash"),
        put_back: l.pick("在 Finder 的废纸篓里右键「放回原处」", "use Put Back in the Finder's Trash"),
        restorable: l.pick("能在 Finder 里放回", "can be put back from the Finder"),
        installers: l.pick(".dmg、.pkg", ".dmg, .pkg"),
        find_programs: "command -v",
        print_clipboard: "pbpaste",
    }
}

pub fn command_line(program: &Path, args: &str) -> String {
    let program = program.written();
    if program.contains(|c: char| c.is_whitespace() || c == '\'') {
        format!("'{}' {args}", program.replace('\'', r"'\''"))
    } else {
        format!("{program} {args}")
    }
}

pub fn same_var(a: &str, b: &str) -> bool {
    a == b
}

pub fn plain(real: PathBuf) -> PathBuf {
    real
}

pub fn spelled(path: &str) -> String {
    path.to_owned()
}

pub fn other_spellings(_: &str) -> Vec<String> {
    vec![]
}

pub fn takes_name(_: &str) -> bool {
    true
}

pub fn decoded(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

pub fn leads_to(at: &Path, target: &Path) -> bool {
    std::fs::read_link(at).is_ok_and(|t| t == target)
}

pub fn remove_link(at: &Path) -> io::Result<()> {
    std::fs::remove_file(at)
}

pub fn replace_link(new: &Path, at: &Path) -> io::Result<()> {
    std::fs::rename(new, at)
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

pub fn remove_file(file: &Path) -> io::Result<()> {
    std::fs::remove_file(file)
}

pub fn remove_dir_all(dir: &Path) -> io::Result<()> {
    std::fs::remove_dir_all(dir)
}

pub fn file_is_free(_: &Path) -> io::Result<()> {
    Ok(())
}

pub fn wait_until_free(_: &Path) -> io::Result<()> {
    Ok(())
}

pub fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, new, CWD, old, RenameFlags::EXCHANGE)?)
}

pub fn owner_only(dir: &Path) -> io::Result<()> {
    set_mode(dir, 0o700)
}

pub fn create_private(path: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(path)
}

/// Open `path` to read, without waiting for a writer where it is a pipe.
pub fn open_at_once(path: &Path) -> io::Result<File> {
    let at_once = rustix::fs::OFlags::NONBLOCK.bits() as i32;
    std::fs::OpenOptions::new().read(true).custom_flags(at_once).open(path)
}

#[cfg(target_os = "macos")]
pub fn path_of(file: &File) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Ok(std::ffi::OsString::from_vec(rustix::fs::getpath(file)?.into_bytes()).into())
}

#[cfg(not(target_os = "macos"))]
pub fn path_of(file: &File) -> io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// The mark the system's own browser puts on what it downloads (`com.apple.quarantine`): not looked at by the
/// person yet, since when, and by which program.
#[cfg(target_os = "macos")]
pub fn mark_downloaded(file: &Path) -> io::Result<()> {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mark = format!("0081;{at:08x};Janus;");
    let flags = rustix::fs::XattrFlags::empty();
    Ok(rustix::fs::setxattr(file, "com.apple.quarantine", mark.as_bytes(), flags)?)
}

#[cfg(not(target_os = "macos"))]
pub fn mark_downloaded(_: &Path) -> io::Result<()> {
    Ok(())
}

pub fn set_mode(file: &Path, mode: u32) -> io::Result<()> {
    std::fs::set_permissions(file, Permissions::from_mode(mode))
}

pub fn is_executable(of: &Metadata) -> bool {
    of.permissions().mode() & 0o111 != 0
}

pub fn on_disk(file: &Path) -> io::Result<()> {
    for written in [Some(file), file.parent()].into_iter().flatten() {
        File::open(written)?.sync_all()?;
    }
    Ok(())
}

pub fn file_number(path: &Path) -> io::Result<i64> {
    Ok(std::fs::metadata(path)?.ino() as i64)
}

pub fn names_of(file: &File) -> io::Result<u64> {
    Ok(file.metadata()?.nlink())
}

/// An exclusive record lock (`fcntl`). It belongs to this process, not to the open file as a `flock`
/// does: each process Janus starts has a copy of every descriptor until its `exec` closes it, and with
/// a `flock` one started as Janus was ending kept the lock for that moment, so a Janus started
/// right after was refused. It also goes when the process closes any descriptor of the file.
pub fn lock(file: &File) -> io::Result<bool> {
    use rustix::fs::{FlockOperation, fcntl_lock};
    use rustix::io::Errno;
    match fcntl_lock(file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(true),
        // Held by another process: the system answers with either.
        Err(Errno::AGAIN | Errno::ACCESS) => Ok(false),
        Err(err) => Err(err.into()),
    }
}

pub fn signature(_: &Path) -> io::Result<super::Signature> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "only Windows programs carry this signature"))
}

/// What `cmd` prints; its error output when it fails.
fn printed(cmd: &mut std::process::Command) -> io::Result<Vec<u8>> {
    use crate::process::Start;
    let out = cmd.start_output()?;
    if out.status.success() { Ok(out.stdout) } else { Err(io::Error::other(String::from_utf8_lossy(&out.stderr))) }
}

pub fn running_programs() -> io::Result<Vec<PathBuf>> {
    let listed = printed(std::process::Command::new("ps").args(["-axww", "-o", "comm="]))?;
    Ok(String::from_utf8_lossy(&listed).lines().map(PathBuf::from).collect())
}

/// `-c` clones on APFS, and copies where that cannot be done.
pub fn copy_program(from: &Path, to: &Path) -> io::Result<()> {
    printed(std::process::Command::new("cp").args(["-c", "-R", "-p"]).arg(from).arg(to)).map(drop)
}

/// The Trash of macOS (`NSFileManager.trashItem`), so the Finder can put it back.
#[cfg(target_os = "macos")]
pub fn trash(path: &Path) -> anyhow::Result<PathBuf> {
    use anyhow::Context;
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.written()));
    let mut went = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut went))
        .map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))?;
    let went = went.and_then(|u| u.path()).context("废纸篓没有说放到了哪里")?;
    Ok(PathBuf::from(went.to_string()))
}

#[cfg(not(target_os = "macos"))]
pub fn trash(_: &Path) -> anyhow::Result<PathBuf> {
    anyhow::bail!("只有 macOS 上能移到废纸篓")
}

/// The Finder keeps no note of its own beside it.
pub fn put_back(went: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(went, to)
}

pub fn network_addresses() -> Vec<(String, IpAddr)> {
    use nix::net::if_::InterfaceFlags;
    let found = nix::ifaddrs::getifaddrs().into_iter().flatten().filter_map(|i| {
        let up = i.flags.contains(InterfaceFlags::IFF_UP | InterfaceFlags::IFF_RUNNING);
        let at = i.address.filter(|_| up)?;
        let four = at.as_sockaddr_in().map(|a| IpAddr::V4(a.ip()));
        let ip = four.or_else(|| at.as_sockaddr_in6().map(|a| IpAddr::V6(Ipv6Addr::from(a.ip().octets()))))?;
        Some((i.interface_name, ip))
    });
    found.collect()
}

/// The person's login shell: theirs, else zsh, macOS's own.
fn login_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "/bin/zsh".into())
}

pub fn terminal_shell() -> String {
    format!("{} -ilc", login_shell())
}

pub fn shell_env() -> Vec<(String, String)> {
    vec![]
}

pub fn terminal_note(_: Lang) -> &'static str {
    ""
}

/// What of Janus's own environment a terminal's command gets: who and where the person is, and how to reach
/// the network; their shell setup does the rest.
const PASSED: &[&str] =
    &["USER", "LOGNAME", "PATH", "TMPDIR", "LANG", "http_proxy", "https_proxy", "all_proxy", "no_proxy"];

pub fn in_terminal(command: &str, home: &Path) -> io::Result<Command> {
    let mut cmd = Command::new(login_shell());
    cmd.args(["-ilc", command]).env_clear().env("HOME", home).env("SHELL", login_shell()).env("TERM", "dumb");
    cmd.envs(PASSED.iter().filter_map(|k| Some((k, std::env::var(k).ok()?))));
    Ok(cmd)
}

pub fn in_shell(command: &str, home: &Path, env: Option<&[(String, String)]>) -> Command {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", command]);
    if let Some(env) = env {
        cmd.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
    }
    cmd.env("HOME", home);
    cmd
}

/// Processes: one started with what it starts leads a process group of its own, which is asked to end
/// (TERM) and then ended (KILL).
pub mod process {
    use rustix::process::{Pid, Signal, kill_process_group, test_kill_process, test_kill_process_group};
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::process::Command;
    use std::time::Duration;

    /// A process just started, of the standard library or of tokio.
    pub trait Started {
        fn pid(&self) -> Option<u32>;
    }
    impl Started for std::process::Child {
        fn pid(&self) -> Option<u32> {
            Some(self.id())
        }
    }
    impl Started for tokio::process::Child {
        fn pid(&self) -> Option<u32> {
            self.id()
        }
    }

    /// Have macOS set up its notifications (`notify(3)`) before a process is started. The standard library
    /// starts a program named without its path and given a `PATH` of its own through `fork`, and there the
    /// system's own code looks at that setup before the program runs: while another thread is in the middle
    /// of it, for the first time in this process, it finds it half done and kills the new process ("os_once_t
    /// is corrupt"). Asking about a number nobody has does the setup, or waits for whoever is at it.
    #[cfg(target_os = "macos")]
    pub fn before_starting() {
        static SET_UP: std::sync::Once = std::sync::Once::new();
        SET_UP.call_once(|| {
            system_notifications();
        });
    }
    #[cfg(not(target_os = "macos"))]
    pub fn before_starting() {}

    #[cfg(target_os = "macos")]
    pub(super) fn system_notifications() -> bool {
        // In libSystem, which every program has. It takes a number and gives a yes or no.
        unsafe extern "C" {
            safe fn notify_is_valid_token(token: std::ffi::c_int) -> bool;
        }
        notify_is_valid_token(1)
    }

    pub fn alone(_: &mut Command) {}

    pub fn heads_a_family(cmd: &mut Command) {
        cmd.process_group(0);
    }

    /// The process group a process leads, by its pid.
    pub struct Family(Option<Pid>);

    impl Family {
        pub fn of(head: &impl Started) -> io::Result<Family> {
            Ok(Family(head.pid().and_then(|p| i32::try_from(p).ok()).and_then(Pid::from_raw)))
        }

        /// Through the system call, not the `kill` command: procps-ng's `kill` (Debian, 4.0) reads
        /// `kill -TERM -<group>` as a signal to every process it may signal, which ended the whole
        /// test run on Linux; BSD `kill` reads it right. A group that is gone already is no error.
        pub fn stop(&self, grace: Duration) {
            let Some(group) = self.0 else { return };
            let _ = kill_process_group(group, Signal::TERM);
            std::thread::spawn(move || {
                std::thread::sleep(grace);
                let _ = kill_process_group(group, Signal::KILL);
            });
        }

        /// Signal 0 reaches one of it.
        pub fn is_running(&self) -> bool {
            self.0.is_some_and(|group| test_kill_process_group(group).is_ok())
        }

        /// Nothing holds a group to Janus.
        pub fn let_go(self) {}
    }

    /// Runs the program given after it, in its own place, and ends its process group once the other end
    /// of its input closes: Janus holds that end.
    const ENDS_WITH_JANUS: &str =
        r#"exec 3<&0; (while read -r _; do :; done; kill -TERM 0) <&3 >/dev/null 2>&1 & exec "$@" 3<&-"#;

    pub fn ending_with_janus(program: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", ENDS_WITH_JANUS, "sh", program]);
        cmd
    }

    /// Signal 0 reaches it.
    pub fn is_running(pid: u32) -> bool {
        i32::try_from(pid).ok().and_then(Pid::from_raw).is_some_and(|p| test_kill_process(p).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use crate::process::Start;

    /// How long `start_beside_the_setup` waits, when a test starts it in a process of its own.
    #[cfg(target_os = "macos")]
    const AFTER: &str = "JANUS_TEST_START_AFTER";

    /// For `a_process_starts_while_the_system_sets_up`: starts a program through `fork` while another
    /// thread is the first to use the system's notifications.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "a process a_process_starts_while_the_system_sets_up starts"]
    fn start_beside_the_setup() {
        let Ok(after) = std::env::var(AFTER) else { return };
        let after = std::time::Duration::from_micros(after.parse().unwrap());
        let both = std::sync::Barrier::new(2);
        let ended = std::thread::scope(|s| {
            s.spawn(|| {
                both.wait();
                let began = std::time::Instant::now();
                while began.elapsed() < after {}
                super::process::system_notifications();
            });
            both.wait();
            std::process::Command::new("true").env("PATH", "/usr/bin:/bin").start_status().unwrap()
        });
        assert!(ended.success(), "{ended}");
    }

    /// The setup happens once in a process, so each try is a process of its own.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_process_starts_while_the_system_sets_up() {
        let me = std::env::current_exe().unwrap();
        let failed: Vec<String> = (0..150)
            .filter_map(|i| {
                let mut helper = std::process::Command::new(&me);
                helper.args(["--exact", "sys::unix::tests::start_beside_the_setup", "--ignored"]);
                let out = helper.env(AFTER, (i * 2).to_string()).start_output().unwrap();
                let said = String::from_utf8_lossy(&out.stdout).into_owned();
                assert!(said.contains("running 1 test"), "{said}");
                (!out.status.success()).then_some(said)
            })
            .collect();
        assert!(failed.is_empty(), "{} of 150: {}", failed.len(), failed[0]);
    }

    /// Processes started side by side hold none of each other's pipes: each lists the descriptors
    /// it was given, and they are those of one started alone. The two ways the standard library
    /// starts one take turns: a program named without its path and given a `PATH` of its own, as
    /// an agent run by `node` is, goes through `fork`, any other through `posix_spawn`.
    #[test]
    fn processes_started_together_hold_none_of_each_others_pipes() {
        let given = |forked: bool| {
            let mut ls = std::process::Command::new(if forked { "ls" } else { "/bin/ls" });
            let out = ls.env("PATH", "/usr/bin:/bin").arg("/dev/fd").start_output().unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        let alone = &given(false);
        let odd: Vec<String> = std::thread::scope(|s| {
            let starting: Vec<_> = (0..8)
                .map(|t| s.spawn(move || (0..250).map(|i| given((t + i) % 2 == 0)).filter(|g| g != alone).collect()))
                .collect();
            starting.into_iter().flat_map(|t| -> Vec<String> { t.join().unwrap() }).collect()
        });
        assert!(odd.is_empty(), "{} of 2000 were given more than {alone:?}: {:?}", odd.len(), odd.first());
    }
}
