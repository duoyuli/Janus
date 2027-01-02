//! What a piece of work costs: the instructions the processor retired for it, which hardly depend on
//! what else the machine does, and this thread's own time beside them.

use std::time::Duration;

/// What this process has used so far.
#[derive(Clone, Copy)]
pub struct Used {
    /// Instructions and cycles; `None` on a system that does not count them for a program.
    pub counted: Option<(u64, u64)>,
    pub cpu: Duration,
}

/// A Mac whose processor is counted for a program; its virtual machine answers 0, which is no cost but a
/// missing counter, and stops the bench.
#[cfg(target_os = "macos")]
fn counted() -> Option<(u64, u64)> {
    let mut read = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    // SAFETY: this process's own usage, written to a struct of the version asked for.
    let done = unsafe { libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, read.as_mut_ptr().cast()) };
    assert_eq!(done, 0, "the system does not tell what this process used: {}", std::io::Error::last_os_error());
    // SAFETY: the call above filled it, and every bit pattern of its integers is one.
    let read = unsafe { read.assume_init() };
    assert!(read.ri_instructions > 0, "no instructions are counted here (a virtual machine): run it on the Mac itself");
    Some((read.ri_instructions, read.ri_cycles))
}

#[cfg(not(target_os = "macos"))]
fn counted() -> Option<(u64, u64)> {
    None
}

pub fn used() -> Used {
    Used { counted: counted(), cpu: janus_base::testkit::system::thread_cpu() }
}

/// One measure of a case: what one time through costs, in the cheapest of a few rounds.
pub struct Cost {
    pub times: u64,
    pub instructions: Option<f64>,
    pub cycles: Option<f64>,
    pub nanoseconds: f64,
}

/// How long a case is run before it is measured, and each round of it: the system counts a thread's time
/// in steps of 15 ms on Windows.
const WARM: Duration = Duration::from_millis(10);
const ROUND: Duration = Duration::from_millis(if cfg!(windows) { 300 } else { 12 });
const ROUNDS: usize = 4;

/// Measure `once`.
pub fn cost(once: &mut dyn FnMut()) -> Cost {
    let (from, mut times) = (used().cpu, 0u64);
    while times < 2 || used().cpu - from < WARM {
        once();
        times += 1;
    }
    let each = (used().cpu - from) / times as u32;
    let times = (ROUND.as_nanos() / each.as_nanos().max(1)).clamp(1, 1_000_000) as u64;
    let rounds: Vec<Cost> = (0..ROUNDS)
        .map(|_| {
            let before = used();
            for _ in 0..times {
                once();
            }
            let after = used();
            let per = |spent: u64| spent as f64 / times as f64;
            let counted = before.counted.zip(after.counted);
            Cost {
                times,
                instructions: counted.map(|(a, b)| per(b.0 - a.0)),
                cycles: counted.map(|(a, b)| per(b.1 - a.1)),
                nanoseconds: per((after.cpu - before.cpu).as_nanos() as u64),
            }
        })
        .collect();
    let least = |of: fn(&Cost) -> Option<f64>| rounds.iter().filter_map(of).min_by(f64::total_cmp);
    Cost {
        times,
        instructions: least(|c| c.instructions),
        cycles: least(|c| c.cycles),
        nanoseconds: least(|c| Some(c.nanoseconds)).unwrap_or_default(),
    }
}
