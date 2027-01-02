//! Starting processes one at a time (`Start`, `StartAsync`), and ending one together with what it
//! spawned (`Family`): an ACP runtime and the agent it started, a command MCP server and its children.

use crate::sys;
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
    let starting = STARTING.lock().unwrap_or_else(|p| p.into_inner());
    sys::process::before_starting();
    starting
}

// The one place that starts them.
#[expect(clippy::disallowed_methods)]
fn spawn(cmd: &mut std::process::Command) -> io::Result<std::process::Child> {
    let _starting = one_at_a_time();
    cmd.spawn()
}

// The one place that starts them.
#[expect(clippy::disallowed_methods)]
fn spawn_async(cmd: &mut tokio::process::Command) -> io::Result<tokio::process::Child> {
    let _starting = one_at_a_time();
    cmd.spawn()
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

    /// `start`, and what it starts in turn can be ended with it.
    fn start_family(&mut self) -> io::Result<(std::process::Child, Family)>;
}

impl Start for std::process::Command {
    fn start(&mut self) -> io::Result<std::process::Child> {
        sys::process::alone(self);
        spawn(self)
    }

    fn start_family(&mut self) -> io::Result<(std::process::Child, Family)> {
        sys::process::heads_a_family(self);
        let child = spawn(self)?;
        let family = Family::of(&child)?;
        Ok((child, family))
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

    /// `start`, and what it starts in turn can be ended with it.
    fn start_family(&mut self) -> io::Result<(tokio::process::Child, Family)>;
}

impl StartAsync for tokio::process::Command {
    fn start(&mut self) -> io::Result<tokio::process::Child> {
        sys::process::alone(self.as_std_mut());
        spawn_async(self)
    }

    fn start_family(&mut self) -> io::Result<(tokio::process::Child, Family)> {
        sys::process::heads_a_family(self.as_std_mut());
        let child = spawn_async(self)?;
        let family = Family::of(&child)?;
        Ok((child, family))
    }

    fn start_output(&mut self) -> impl Future<Output = io::Result<Output>> + Send {
        let child = self.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).start();
        async move { child?.wait_with_output().await }
    }
}

/// How long what `Family::stop` ends has to finish by itself, where it can be asked to, before it is ended.
pub const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// A process started by `start_family` with everything it started: one that is ended leaves nothing of
/// it behind. On Windows all of it also ends when this is dropped, and with Janus, however that ends; on
/// macOS what watches its stdin does.
pub struct Family(sys::process::Family);

impl Family {
    fn of(head: &impl sys::process::Started) -> io::Result<Family> {
        sys::process::Family::of(head).map(Family)
    }

    /// End all of it, even when the first process already exited, since what it spawned may not have:
    /// asked to now and ended after `STOP_GRACE` where the system can ask, else ended now. Not for one
    /// whose first process was waited for: macOS may have given its number to another.
    pub fn stop(&self) {
        self.stop_after(STOP_GRACE);
    }

    fn stop_after(&self, grace: std::time::Duration) {
        self.0.stop(grace);
    }

    /// Whether anything of it still runs. Ask once its first process was waited for: until then that one
    /// counts, even when it has exited. On Windows the last of it may be a few milliseconds from gone when nothing
    /// counts any more, and hold its files as long: what moves or removes them waits for that (`sys::once_free`).
    pub fn is_running(&self) -> bool {
        self.0.is_running()
    }

    /// Leave what still runs of it to go on by itself, as after a command in a terminal.
    pub fn let_go(self) {
        self.0.let_go();
    }
}

/// The command that runs `program` (its arguments are added to it) so that it ends with Janus even when
/// nothing of Janus is left to stop it, started by `start_family` with its stdin piped and kept open.
pub fn ending_with_janus(program: &str) -> std::process::Command {
    sys::process::ending_with_janus(program)
}

/// Whether process `pid` still runs.
pub fn is_running(pid: u32) -> bool {
    sys::process::is_running(pid)
}

#[cfg(test)]
mod tests {
    use super::{Family, Start, is_running};
    use std::io::BufRead;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    /// A Python that starts another one, says its pid and goes on; the other, whose pid comes last, is
    /// deaf to TERM when `deaf`.
    fn family(deaf: bool) -> (Child, Family, u32) {
        let deaf = if deaf { "import signal; signal.signal(signal.SIGTERM, signal.SIG_IGN)" } else { "pass" };
        let other = format!("{deaf}\nimport time; print(1, flush=True); time.sleep(60)");
        let code = format!(
            "import subprocess, sys, time\n\
             c = subprocess.Popen([sys.executable, '-c', {other:?}], stdout=subprocess.PIPE)\n\
             c.stdout.readline(); print(c.pid, flush=True); time.sleep(60)"
        );
        let mut cmd = Command::new("python3");
        let (mut head, family) = cmd.args(["-c", &code]).stdout(Stdio::piped()).start_family().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(head.stdout.take().unwrap()).read_line(&mut line).unwrap();
        (head, family, line.trim().parse().unwrap())
    }

    /// Whether `ended` comes to hold. What was ended is gone a moment later, and on Windows its family is over
    /// before it is: each is waited for by itself, neither is held against the other.
    fn comes(ended: impl Fn() -> bool) -> bool {
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            ended()
        })
    }

    /// The first goes alone: what it started is still of the family, until that is gone too (AT-02).
    /// Nobody stopped the family, so nothing of it ends while it is looked at.
    #[test]
    fn what_a_head_started_is_of_its_family_after_it() {
        let (mut head, family, other) = family(false);
        crate::testkit::system::end(head.id());
        head.wait().unwrap();
        assert!(is_running(other) && family.is_running(), "what it started is still of it");
        crate::testkit::system::end(other);
        assert!(comes(|| !family.is_running()), "nothing is left of it");
    }

    /// The first goes when asked; what it started does not listen and is still ended (AT-02).
    #[test]
    fn a_family_is_ended_even_when_its_head_goes_first() {
        let (mut head, family, other) = family(true);
        let grace = Duration::from_millis(300);
        let asked = std::time::Instant::now();
        family.stop_after(grace);
        head.wait().unwrap();
        assert!(comes(|| !is_running(other)), "what ignored TERM is ended");
        // However late this looks, it was not ended before the grace was over. Windows does not ask.
        assert!(cfg!(windows) || asked.elapsed() >= grace, "TERM alone should not end it");
        assert!(comes(|| !family.is_running()), "nothing is left of it");
    }

    /// Ending one family leaves another alone, and one let go runs on.
    #[test]
    fn only_the_family_stopped_is_ended() {
        let ((mut a, stopped, of_a), (mut b, kept, of_b)) = (family(false), family(false));
        stopped.stop();
        a.wait().unwrap();
        assert!(comes(|| !is_running(of_a)) && is_running(b.id()) && is_running(of_b));
        kept.let_go();
        std::thread::sleep(Duration::from_millis(300));
        assert!(is_running(b.id()) && is_running(of_b));
        for pid in [b.id(), of_b] {
            crate::testkit::system::end(pid);
        }
        b.wait().unwrap();
    }
}
