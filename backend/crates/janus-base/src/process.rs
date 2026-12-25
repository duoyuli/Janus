//! Starting processes one at a time (`Start`, `StartAsync`), and ending one together with what it
//! spawned: an ACP runtime and the agent it started, a command MCP server and its children. Each
//! of those runs as the leader of its own process group, and the whole group is ended.

use std::io;
use std::process::{ExitStatus, Output, Stdio};
use std::sync::{Mutex, MutexGuard};

/// Held while a process is started, from making its pipes until it runs. macOS makes a pipe first
/// and marks it close-on-exec after (it has no `pipe2`); a process another thread starts in
/// between keeps a copy of the pipe for as long as it lives, and whoever reads that pipe to its end
/// waits as long: `spawn` itself, which reads one to learn whether the program ran, or the reader
/// of a command's output. With an agent as the other process that is the length of its session,
/// with the thread blocked and no timeout to end it. A process has one table of descriptors, so
/// this is one lock for the process.
static STARTING: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    STARTING.lock().unwrap_or_else(|p| p.into_inner())
}

/// How every command is started, in place of the standard library's own methods, which
/// `clippy.toml` turns away: one at a time (`STARTING`).
pub trait Start {
    /// `Command::spawn`.
    fn start(&mut self) -> io::Result<std::process::Child>;

    /// `Command::output`, with nothing on its stdin.
    fn start_output(&mut self) -> io::Result<Output>;

    /// `Command::status`.
    fn start_status(&mut self) -> io::Result<ExitStatus>;
}

impl Start for std::process::Command {
    // The one place that starts them.
    #[expect(clippy::disallowed_methods)]
    fn start(&mut self) -> io::Result<std::process::Child> {
        let _starting = one_at_a_time();
        self.spawn()
    }

    fn start_output(&mut self) -> io::Result<Output> {
        self.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).start()?.wait_with_output()
    }

    fn start_status(&mut self) -> io::Result<ExitStatus> {
        self.start()?.wait()
    }
}

/// `Start` for the async runtime's commands.
pub trait StartAsync {
    /// `Command::spawn`.
    fn start(&mut self) -> io::Result<tokio::process::Child>;

    /// `Command::output`, with nothing on its stdin.
    fn start_output(&mut self) -> impl Future<Output = io::Result<Output>> + Send;
}

impl StartAsync for tokio::process::Command {
    // The one place that starts them.
    #[expect(clippy::disallowed_methods)]
    fn start(&mut self) -> io::Result<tokio::process::Child> {
        let _starting = one_at_a_time();
        self.spawn()
    }

    fn start_output(&mut self) -> impl Future<Output = io::Result<Output>> + Send {
        let child = self.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).start();
        async move { child?.wait_with_output().await }
    }
}

/// How long a process group has to finish after TERM before it gets KILL.
pub const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// End the process group `pid` leads: TERM now, KILL after `STOP_GRACE` for whatever ignored it,
/// even when the leader already exited, since what it spawned may not have.
pub fn stop_group(pid: u32) {
    stop_group_after(pid, STOP_GRACE);
}

fn stop_group_after(pid: u32, grace: std::time::Duration) {
    signal_group(pid, Signal::Term);
    std::thread::spawn(move || {
        std::thread::sleep(grace);
        signal_group(pid, Signal::Kill);
    });
}

/// How `signal_group` ends a group: asking first, then for good.
#[derive(Clone, Copy)]
enum Signal {
    Term,
    Kill,
}

/// Signal the process group `pid` leads (a process started with `process_group(0)`: a runtime
/// and the agent it started, a command MCP server and what it spawned). Through the system call,
/// not the `kill` command: procps-ng's `kill` (Debian, 4.0) reads `kill -TERM -<group>` as a
/// signal to every process it may signal, which ended the whole test run on Linux; BSD `kill`
/// reads it right. A group that is gone already is no error.
fn signal_group(pid: u32, sig: Signal) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal as Sig, kill_process_group};
        let sig = match sig {
            Signal::Term => Sig::TERM,
            Signal::Kill => Sig::KILL,
        };
        if let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) {
            let _ = kill_process_group(pid, sig);
        }
    }
    #[cfg(not(unix))]
    let _ = (pid, sig);
}

#[cfg(all(test, unix))]
mod tests {
    use super::Start;
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    use std::time::Duration;

    /// The leader goes at TERM; what it started ignores TERM and is still ended (AT-02).
    #[test]
    fn a_group_is_ended_even_when_its_leader_goes_first() {
        let mut leader = std::process::Command::new("/bin/sh")
            // The child says its pid only once it ignores TERM: `echo $!` could be read, and TERM
            // sent, before the subshell had set its trap.
            .args(["-c", "(trap '' TERM; exec /bin/sh -c 'echo $$; exec sleep 30') & wait"])
            .stdout(std::process::Stdio::piped())
            .process_group(0)
            .start()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(leader.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let child = rustix::process::Pid::from_raw(line.trim().parse().unwrap()).unwrap();
        let grace = Duration::from_millis(300);
        let asked = std::time::Instant::now();
        super::stop_group_after(leader.id(), grace);
        leader.wait().unwrap();
        // On a busy machine the grace can be over before this looks; only within it does
        // "still there" say TERM did not end it.
        let alive = rustix::process::test_kill_process(child).is_ok();
        assert!(alive || asked.elapsed() >= grace, "TERM alone should not end it");
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            rustix::process::test_kill_process(child).is_err()
        });
        assert!(gone, "the group's KILL should end what ignored TERM");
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
