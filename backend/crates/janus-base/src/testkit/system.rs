//! What tests need of the operating system that Janus itself never does: a folder that takes no new file,
//! a file nobody can read, whose a file is, a process ended from outside. As `sys`, in its own words.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

/// The whole path `path` stands for, written as on macOS (`/w/a.rs`): as this system writes one.
#[cfg(unix)]
pub fn whole(path: &str) -> String {
    path.to_owned()
}

#[cfg(windows)]
pub fn whole(path: &str) -> String {
    format!("C:{}", path.replace('/', "\\"))
}

/// The file name `name`, one with a quote, a backslash or a control character in it: as it is where the
/// system takes it, with characters as unusual where it does not.
pub fn odd(name: &str) -> String {
    let taken = |c: char| if c.is_control() || !crate::sys::takes_name(&format!("a{c}a")) { None } else { Some(c) };
    let other = |c: char| match c {
        '"' => '\'',
        '\\' => '^',
        _ => '&',
    };
    if cfg!(target_os = "macos") {
        name.to_owned()
    } else {
        name.chars().map(|c| taken(c).unwrap_or(other(c))).collect()
    }
}

/// Whether nobody but this account can read `path`, a file of credentials or its folder.
#[cfg(unix)]
pub fn is_owner_only(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let about = std::fs::metadata(path).unwrap();
    about.permissions().mode() & 0o777 == if about.is_dir() { 0o700 } else { 0o600 }
}

/// Never yet: `sys::owner_only` does nothing on Windows, so what is asked here is not so.
#[cfg(windows)]
pub fn is_owner_only(_: &Path) -> bool {
    false
}

/// Let `folder` take new files and let go of those in it, or not.
pub fn set_writable(folder: &Path, writable: bool) {
    // Windows also lets a file go by the right on the file itself, so that is refused all the way down.
    set(folder, writable, 0o555, &["(WD,AD,DC)", "(OI)(CI)(DE)"]);
}

/// Let `file` be read, or not.
pub fn set_readable(file: &Path, readable: bool) {
    set(file, readable, 0o000, &["(R)"]);
}

#[cfg(unix)]
fn set(path: &Path, allowed: bool, denied: u32, _: &[&str]) {
    use std::os::unix::fs::PermissionsExt;
    let given = if path.is_dir() { 0o755 } else { 0o644 };
    let mode = if allowed { given } else { denied };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Everyone (`S-1-1-0`), this account and administrators too, is refused the rights `denied`.
#[cfg(windows)]
fn set(path: &Path, allowed: bool, _: u32, denied: &[&str]) {
    use crate::process::Start;
    let mut icacls = std::process::Command::new("icacls");
    icacls.arg(path);
    if allowed {
        icacls.args(["/remove:d", "*S-1-1-0"]);
    } else {
        icacls.arg("/deny").args(denied.iter().map(|rights| format!("*S-1-1-0:{rights}")));
    }
    let out = icacls.start_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}

/// Put a program at `at` that runs the Python script `script` with what it is started with.
#[cfg(unix)]
pub fn python_program(at: &Path, script: &Path) {
    std::fs::write(at, format!("#!/bin/sh\nexec python3 '{}' \"$@\"\n", script.display())).unwrap();
    crate::sys::make_executable(at).unwrap();
}

/// Windows starts only programs of its own: this is the launcher pip gives the commands of a package, which
/// runs the Python named in it on the archive at its end. Made once for each script, then copied.
#[cfg(windows)]
pub fn python_program(at: &Path, script: &Path) {
    use crate::process::Start;
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    const MAKE: &str = "
import io, os, sys, zipfile, pip
launcher = os.path.join(os.path.dirname(pip.__file__), '_vendor', 'distlib', 't64.exe')
archive = io.BytesIO()
with zipfile.ZipFile(archive, 'w') as z:
    z.writestr('__main__.py', f'import runpy\\nrunpy.run_path({sys.argv[1]!r}, run_name=\"__main__\")\\n')
sys.stdout.buffer.write(open(launcher, 'rb').read() + f'#!\"{sys.executable}\"\\n'.encode() + archive.getvalue())
";
    static MADE: LazyLock<Mutex<HashMap<std::path::PathBuf, Vec<u8>>>> = LazyLock::new(Mutex::default);
    let mut made = MADE.lock().unwrap();
    let program = made.entry(script.to_path_buf()).or_insert_with(|| {
        let out = std::process::Command::new("python3").args(["-c", MAKE]).arg(script).start_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    });
    std::fs::write(at, program).unwrap();
}

/// End process `pid` for good.
#[cfg(unix)]
pub fn end(pid: u32) {
    let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
    // One gone already is what was asked for.
    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
}

#[cfg(windows)]
pub fn end(pid: u32) {
    use crate::process::Start;
    // One gone already is what was asked for.
    let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).start_output();
}

/// Let every process this one starts from now on have a copy of `file`'s handle.
#[cfg(unix)]
pub fn hand_down(file: &File) {
    rustix::io::fcntl_setfd(file, rustix::io::FdFlags::empty()).unwrap();
}

#[cfg(windows)]
pub fn hand_down(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    // SAFETY: the handle is open for as long as `file` is.
    let set = unsafe { SetHandleInformation(file.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    assert_ne!(set, 0, "{}", std::io::Error::last_os_error());
}

/// How long this thread has been computing.
#[cfg(unix)]
pub fn thread_cpu() -> Duration {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[cfg(windows)]
pub fn thread_cpu() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let [mut created, mut ended, mut system, mut own] = [FILETIME::default(); 4];
    // SAFETY: this thread's own handle needs no closing, and each time is written to a variable of its own.
    let read = unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut ended, &mut system, &mut own) };
    assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(system) + ticks(own)) * 100)
}
