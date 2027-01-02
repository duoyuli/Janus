//! What tests need of the operating system that Janus itself never does: a folder that takes no new file,
//! a file nobody can read, whose a file is, a process ended from outside. As `sys`, in its own words.

use std::fs::File;
use std::path::{Path, PathBuf};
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

/// Whether `path`, a file of credentials or its folder, lets in only whom `sys::owner_only` does.
#[cfg(unix)]
pub fn is_owner_only(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let about = std::fs::metadata(path).unwrap();
    about.permissions().mode() & 0o777 == if about.is_dir() { 0o700 } else { 0o600 }
}

/// Whether only they can read `path`, a file made in a folder closed like that. On Unix it is so by its own
/// permissions; on Windows by what it takes from the folder, or by its own.
pub fn only_owner_reads(path: &Path) -> bool {
    #[cfg(windows)]
    return {
        let (_, entries) = access_list(path);
        let own = |flags: &str| ["SY", "BA", &this_account()].map(|who| format!("A;{flags};FA;;;{who}"));
        entries == own("ID") || entries == own("")
    };
    #[cfg(unix)]
    is_owner_only(path)
}

/// Asked of Windows' own `icacls`, not of what set it: three entries and no more, for the system, the
/// administrators and this account, not handed down.
#[cfg(windows)]
pub fn is_owner_only(path: &Path) -> bool {
    let (alone, entries) = access_list(path);
    let handed = if path.is_dir() { "OICI" } else { "" };
    let own = ["SY", "BA", &this_account()].map(|who| format!("A;{handed};FA;;;{who}"));
    if !alone || entries != own {
        println!("{}: {entries:?}, on its own: {alone}; wanted {own:?}", path.display());
    }
    alone && entries == own
}

/// `path`'s access list: whether it takes nothing from the folder above, and its entries in the system's
/// notation. Saved to a file, since what `icacls` prints depends on the language and the code page.
#[cfg(windows)]
fn access_list(path: &Path) -> (bool, Vec<String>) {
    let saved = tempfile::NamedTempFile::new().unwrap().into_temp_path();
    run("icacls", &[path.as_os_str(), "/save".as_ref(), saved.as_os_str()]);
    let bytes = std::fs::read(&saved).unwrap();
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    let text = String::from_utf16(&units).unwrap();
    // The name on a line, its list on the next.
    let (flags, entries) = text.lines().nth(1).and_then(|l| l.split_once('(')).unwrap_or_else(|| panic!("{text}"));
    (flags.contains('P'), entries.trim_end_matches(')').split(")(").map(str::to_string).collect())
}

/// This account as an access list names it: by its number (`S-1-5-21-…`), the built-in administrator by `LA`.
#[cfg(windows)]
fn this_account() -> String {
    let out = run("whoami", ["/user", "/fo", "csv", "/nh"].map(std::ffi::OsStr::new).as_slice()).stdout;
    let said = String::from_utf8_lossy(&out).into_owned();
    let number = said.trim().trim_end_matches('"').rsplit('"').next().unwrap();
    if number.ends_with("-500") { "LA".into() } else { number.into() }
}

#[cfg(windows)]
fn run(program: &str, args: &[&std::ffi::OsStr]) -> std::process::Output {
    use crate::process::Start;
    let out = std::process::Command::new(program).args(args).start_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    out
}

/// Let the ordinary accounts of the machine (`S-1-5-32-545`) read `folder` and what comes to be in it.
#[cfg(windows)]
pub fn let_others_in(folder: &Path) {
    run("icacls", &[folder.as_os_str(), "/grant".as_ref(), "*S-1-5-32-545:(OI)(CI)(RX)".as_ref()]);
}

/// Whether `path` lets in anybody but this account, the system and the administrators.
#[cfg(windows)]
pub fn lets_others_in(path: &Path) -> bool {
    let me = this_account();
    access_list(path).1.iter().any(|e| !["SY", "BA", &me].contains(&e.rsplit(';').next().unwrap()))
}

/// Let `folder` take new files and let go of those in it, or not.
pub fn set_writable(folder: &Path, writable: bool) {
    // Windows also lets a file go by the right on the file itself, so that is refused all the way down.
    set(folder, writable, 0o555, &["(WD,AD,DC)", "(OI)(CI)(DE)"]);
    // A file with a list of its own takes nothing from the folder's.
    #[cfg(windows)]
    for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_file() {
            set(&entry.path(), writable, 0, &["(DE)"]);
        }
    }
}

/// Keep `folder` where it is, until what this gives is dropped: it cannot be moved. On macOS it takes no new
/// file, and its own `..` is one; on Windows a file in it is open.
pub fn pin(folder: &Path) -> impl Drop + use<> {
    Pin::new(folder)
}

#[cfg(unix)]
struct Pin(std::path::PathBuf);

#[cfg(unix)]
impl Pin {
    fn new(folder: &Path) -> Pin {
        set_writable(folder, false);
        Pin(folder.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for Pin {
    fn drop(&mut self) {
        set_writable(&self.0, true);
    }
}

#[cfg(windows)]
struct Pin(Option<File>, std::path::PathBuf);

#[cfg(windows)]
impl Pin {
    fn new(folder: &Path) -> Pin {
        let at = folder.join("pinned");
        Pin(Some(File::create(&at).unwrap()), at)
    }
}

#[cfg(windows)]
impl Drop for Pin {
    fn drop(&mut self) {
        // Closed before it goes.
        self.0 = None;
        std::fs::remove_file(&self.1).unwrap();
    }
}

/// Keep `file` as it is, until what this gives is dropped: it can be read, but neither changed nor replaced.
/// On macOS its folder takes no change; on Windows it is open in a program that lets others read it alone.
#[cfg(unix)]
pub fn hold(file: &Path) -> impl Drop + use<> {
    Pin::new(file.parent().unwrap())
}

#[cfg(windows)]
pub fn hold(file: &Path) -> impl Drop + use<> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    struct Open(#[expect(dead_code, reason = "open for as long as it is kept")] File);
    impl Drop for Open {
        fn drop(&mut self) {}
    }
    Open(std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(file).unwrap())
}

/// Make `path`, a file or a folder, look last changed at `at`.
pub fn set_modified(path: &Path, at: std::time::SystemTime) {
    // Opened to read alone where that is enough: a folder cannot be opened to write.
    let mut open = std::fs::OpenOptions::new();
    #[cfg(unix)]
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        open.access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    open.open(path).unwrap().set_modified(at).unwrap();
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
    let refused: Vec<String> = denied.iter().map(|rights| format!("*S-1-1-0:{rights}")).collect();
    let mut args = vec![path.as_os_str()];
    if allowed {
        args.extend(["/remove:d", "*S-1-1-0"].map(std::ffi::OsStr::new));
    } else {
        args.push("/deny".as_ref());
        args.extend(refused.iter().map(|r| std::ffi::OsStr::new(r.as_str())));
    }
    run("icacls", &args);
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

/// Put a start script that runs `script` in `dir`, as npm puts `npx` there: `name` starts it in a terminal,
/// whatever its file is called.
pub fn start_script(dir: &Path, name: &str, script: &Path) {
    #[cfg(unix)]
    python_program(&dir.join(name), script);
    #[cfg(windows)]
    {
        std::fs::write(dir.join(name), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.join(crate::sys::script(name)), format!("@python3 \"{}\" %*\r\n", script.display()))
            .unwrap();
    }
}

/// Whether a program is asked to end and may take its time over it (`process::STOP_GRACE`); on Windows it is
/// ended at once.
pub const ASKED_TO_END: bool = cfg!(unix);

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

/// The path that opens the open `file` again, whatever it is called, on a system that has one.
#[cfg(unix)]
pub fn path_of_open(file: &File) -> Option<PathBuf> {
    Some(PathBuf::from(format!("/dev/fd/{}", std::os::fd::AsRawFd::as_raw_fd(file))))
}

#[cfg(windows)]
pub fn path_of_open(_: &File) -> Option<PathBuf> {
    None
}
