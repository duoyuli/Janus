//! Ending a process Janus started together with what it spawned: an ACP runtime and the agent it
//! started, a command MCP server and its children. Each runs as the leader of its own process
//! group, and the whole group is ended.

/// How long a process group has to finish after TERM before it gets KILL.
pub(crate) const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// End the process group `pid` leads: TERM now, KILL after `STOP_GRACE` for whatever ignored it,
/// even when the leader already exited, since what it spawned may not have.
pub(crate) fn stop_group(pid: u32) {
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
            .spawn()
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
}
