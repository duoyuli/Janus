//! Processes on Windows. One started with what it starts is put in a job object of its own before it runs,
//! and every process that comes of it is in that job too, also one started apart from its parent.
//! Ending the job ends them all, and so does closing its last handle: Janus holds the only one, so
//! they end with Janus however that ends.

use super::done;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD,
    THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenProcess, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, ResumeThread, THREAD_SUSPEND_RESUME, TerminateProcess,
    WaitForSingleObject,
};

/// A process just started, of the standard library or of tokio.
pub trait Started {
    fn pid(&self) -> Option<u32>;
    fn handle(&self) -> Option<RawHandle>;
}
impl Started for std::process::Child {
    fn pid(&self) -> Option<u32> {
        Some(self.id())
    }
    fn handle(&self) -> Option<RawHandle> {
        Some(self.as_raw_handle())
    }
}
impl Started for tokio::process::Child {
    fn pid(&self) -> Option<u32> {
        self.id()
    }
    fn handle(&self) -> Option<RawHandle> {
        self.raw_handle()
    }
}

pub fn before_starting() {}

/// No console window: Janus has none itself, and Windows opens one for each program that wants one.
pub fn alone(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Stopped before its first instruction, until `Family::of` has it in its job.
pub fn heads_a_family(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
}

/// The job a process and what it starts are in.
pub struct Family(OwnedHandle);

impl Family {
    /// Put `head`, started by `heads_a_family`, in a job of its own and let it run. One that cannot be is
    /// ended: it would stay stopped.
    pub fn of(head: &impl Started) -> io::Result<Family> {
        let (Some(pid), Some(process)) = (head.pid(), head.handle()) else {
            return Err(io::Error::other("the process ended before it ran"));
        };
        let family = (|| {
            let job = Family::new()?;
            // SAFETY: both handles are open: `job` holds one, `head` the other.
            done(unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), process) })?;
            resume(pid)?;
            Ok(job)
        })();
        if family.is_err() {
            // SAFETY: `head` holds the handle open.
            unsafe { TerminateProcess(process, 1) };
        }
        family
    }

    fn new() -> io::Result<Family> {
        // SAFETY: no name and no attributes, so no process started later takes a copy of the handle, which is
        // checked before it is owned.
        let job = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            Family(OwnedHandle::from_raw_handle(job))
        };
        job.end_with_handle(true)?;
        Ok(job)
    }

    /// Whether everything in the job ends when its last handle is closed.
    fn end_with_handle(&self, ends: bool) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = if ends { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE } else { 0 };
        // SAFETY: the handle is open, and `limits` is of the type and size named.
        done(unsafe {
            SetInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        })
    }

    /// At once: Windows has nothing to ask a program to end with that has no window and no console.
    pub fn stop(&self, _grace: Duration) {
        // SAFETY: the handle is open. A job with nothing left in it is no error.
        unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
    }

    /// Whether the job has a process left. One that cannot be asked counts as over: nobody waits for it then.
    pub fn is_running(&self) -> bool {
        let mut of = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the handle is open, and `of` is of the type and size named; the length is not asked for.
        let asked = done(unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut of).cast(),
                size_of_val(&of) as u32,
                std::ptr::null_mut(),
            )
        });
        asked.is_ok() && of.ActiveProcesses > 0
    }

    /// What still runs goes on without Janus.
    pub fn let_go(self) {
        // Not let go, it ends here: said by nothing, since the caller has no use for it either way.
        let _ = self.end_with_handle(false);
    }
}

/// Let the one thread of the process `pid`, just started and stopped, run. The standard library keeps no
/// handle of it, so it is looked for.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: each handle is checked before it is owned and closed once; `thread` says its own size, as
    // the calls that fill it ask.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if all == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let all = OwnedHandle::from_raw_handle(all);
        let mut thread = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(all.as_raw_handle(), &mut thread);
        while more != 0 {
            if thread.th32OwnerProcessID == pid {
                let found = OpenThread(THREAD_SUSPEND_RESUME, 0, thread.th32ThreadID);
                if found.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let found = OwnedHandle::from_raw_handle(found);
                return match ResumeThread(found.as_raw_handle()) {
                    u32::MAX => Err(io::Error::last_os_error()),
                    _ => Ok(()),
                };
            }
            more = Thread32Next(all.as_raw_handle(), &mut thread);
        }
    }
    Err(io::Error::other("the new process has no thread"))
}

/// The program itself: its job ends with Janus.
pub fn ending_with_janus(program: &str) -> Command {
    Command::new(program)
}

pub fn is_running(pid: u32) -> bool {
    // SAFETY: the handle is checked before it is owned, and open while it is waited on.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            return false;
        }
        let process = OwnedHandle::from_raw_handle(process);
        WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT
    }
}

pub fn running_programs() -> io::Result<Vec<PathBuf>> {
    let mut found = vec![];
    // SAFETY: the handle is checked before it is owned; `process` says its own size, as the calls that fill it
    // ask.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let all = OwnedHandle::from_raw_handle(all);
        let mut process = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all.as_raw_handle(), &mut process);
        while more != 0 {
            found.extend(program_of(process.th32ProcessID));
            more = Process32NextW(all.as_raw_handle(), &mut process);
        }
    }
    Ok(found)
}

/// The file process `pid` runs; none for one that ended or that this account may not ask about.
fn program_of(pid: u32) -> Option<PathBuf> {
    // The longest path Windows has.
    let mut name = vec![0u16; 32768];
    let mut len = name.len() as u32;
    // SAFETY: the handle is checked before it is owned, and `name` is as long as `len` says.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let process = OwnedHandle::from_raw_handle(process);
        done(QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut len)).ok()?;
    }
    Some(std::ffi::OsString::from_wide(name.get(..len as usize)?).into())
}

#[cfg(test)]
mod tests {
    use super::is_running;
    use crate::process::Start;
    use std::io::BufRead;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    /// Set for `hold_a_family`, when a test runs it in a process of its own.
    const HOLD: &str = "JANUS_TEST_HOLD_FAMILY";

    /// The first line `child` prints that starts with `start`, the rest of it.
    fn said(child: &mut Child, start: &str) -> String {
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let line = out.lines().map_while(Result::ok).find_map(|l| l.strip_prefix(start).map(str::to_owned));
        line.expect("it said so")
    }

    /// A Janus in a process of its own: it starts an agent, which starts another process apart from itself
    /// (`DETACHED_PROCESS`, a group of its own), says both pids and waits to be ended.
    #[test]
    #[ignore = "a process a_family_ends_with_janus starts"]
    fn hold_a_family() {
        if std::env::var_os(HOLD).is_none() {
            return;
        }
        let code = "import subprocess, sys, time\n\
                    c = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'], creationflags=0x208)\n\
                    print('other', c.pid, flush=True); time.sleep(60)";
        let mut cmd = Command::new("python3");
        let (mut head, _family) = cmd.args(["-c", code]).stdout(Stdio::piped()).start_family().unwrap();
        let other = said(&mut head, "other ");
        println!("\nheld {} {other}", head.id());
        std::thread::sleep(Duration::from_secs(60));
    }

    /// Janus ended by force, with no say in it, takes the agent and what the agent started along.
    #[test]
    fn a_family_ends_with_janus() {
        let mut janus = Command::new(std::env::current_exe().unwrap());
        janus.args(["--exact", "sys::windows::process::tests::hold_a_family", "--ignored", "--nocapture"]);
        let mut janus = janus.env(HOLD, "1").stdout(Stdio::piped()).start().unwrap();
        let held: Vec<u32> = said(&mut janus, "held ").split(' ').map(|p| p.parse().unwrap()).collect();
        assert!(held.len() == 2 && held.iter().all(|p| is_running(*p)));
        janus.kill().unwrap();
        janus.wait().unwrap();
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            held.iter().all(|p| !is_running(*p))
        });
        assert!(gone, "nothing Janus started outlives it");
    }

    /// A program that would get a console window has a console without one, started either way: it has no
    /// window to its name (`GetConsoleWindow`), nor does what it starts.
    #[test]
    fn no_window_opens() {
        let ask = "import ctypes; print(ctypes.windll.kernel32.GetConsoleWindow(), flush=True)";
        let code = format!("import subprocess, sys\n{ask}\nsubprocess.run([sys.executable, '-c', {ask:?}])");
        let mut cmd = Command::new("python3");
        let out = cmd.args(["-c", &code]).start_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>(), ["0", "0"]);
        let mut cmd = Command::new("python3");
        let (head, _family) = cmd.args(["-c", &code]).stdout(Stdio::piped()).start_family().unwrap();
        let out = head.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>(), ["0", "0"]);
    }
}
