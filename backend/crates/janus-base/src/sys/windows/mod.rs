//! `sys` on Windows.

mod access;
mod find;
mod in_use;
pub mod process;
mod shell;
mod signature;
mod spelling;
mod text;
mod trash;

pub use find::{found, which};

pub use crate::paths::windows_takes as takes_name;
pub use process::running_programs;
pub use signature::signature;
pub use spelling::{other_spellings, spelled};
pub use text::decoded;

pub use access::{create_private, owner_only};
pub use in_use::{file_is_free, is_in_use, remove_dir_all, remove_file, rename, wait_until_free};
pub use shell::{in_shell, in_terminal, shell_env, terminal_note, terminal_shell};
pub use trash::{put_back, trash};

use super::Words;
use crate::lang::Lang;
use crate::paths::Written;
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::net::IpAddr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_PRIVILEGE_NOT_HELD};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, GetFileInformationByHandle, GetFinalPathNameByHandleW, GetShortPathNameW,
    LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
};
use windows_sys::Win32::System::IO::{DeviceIoControl, OVERLAPPED};

/// Not `HOME`, which Git Bash sets in a form of its own.
pub const HOME_VAR: &str = "USERPROFILE";
pub const TMP_VARS: &[&str] = &["TMPDIR", "TEMP", "TMP"];

/// Where the system and its programs are, and which endings name a program: without `SYSTEMROOT` neither
/// Python nor Node.js starts.
pub const PROGRAM_ENV: &[&str] = &[
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "USERNAME",
    "COMPUTERNAME",
    "ALLUSERSPROFILE",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
];

pub const NOT_IN_A_NAME: &str = r#"\ / : * ? " < > |"#;
pub const PROGRAM_SETTINGS: &[(&str, &str)] = &[
    // Python prints to a pipe in the system's encoding, which an agent reads as UTF-8.
    ("PYTHONIOENCODING", "utf-8"),
    // `GIT_SETTINGS`, for the git an agent runs.
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "core.longpaths"),
    ("GIT_CONFIG_VALUE_0", "true"),
];
pub const GIT_SETTINGS: &[&str] = &["-c", "core.longpaths=true"];
/// Git Credential Manager opens a window, and from it a browser.
pub const SIGN_IN_TIME: std::time::Duration = std::time::Duration::from_secs(180);

pub const SETTINGS_VARS: &[(&str, &str)] = &[("APPDATA", r"AppData\Roaming"), ("LOCALAPPDATA", r"AppData\Local")];
pub const NAMED_FILES: &[(&str, &str)] = &[("GIT_CONFIG_GLOBAL", ".gitconfig"), ("NPM_CONFIG_USERCONFIG", ".npmrc")];
pub const SCRIPT_SUFFIX: &str = ".cmd";

/// Git, ssh and the programs that came from Unix read `HOME` first; PowerShell takes `~` from the drive and the path of `HOMEDRIVE` and
/// `HOMEPATH`, and without them asks Windows for the person's own.
pub fn home_vars(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let drive = match home.components().next() {
        Some(std::path::Component::Prefix(drive)) => PathBuf::from(drive.as_os_str()),
        _ => PathBuf::new(),
    };
    let path = home.strip_prefix(&drive).unwrap_or(home).to_path_buf();
    vec![("HOME", home.to_path_buf()), (HOME_VAR, home.to_path_buf()), ("HOMEDRIVE", drive), ("HOMEPATH", path)]
}

/// By name (`NTUSER.DAT`, its logs), and any link marked both hidden and of the system: Windows makes those.
pub fn is_systems_own(name: &str, of: &Metadata) -> bool {
    let marked = of.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
    name.to_ascii_lowercase().starts_with("ntuser.")
        || of.file_type().is_symlink() && marked == FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
}

pub fn npm(node: &str) -> std::process::Command {
    let beside = Path::new(node).parent().filter(|dir| dir.is_absolute()).map(Path::to_path_buf);
    let on_path = std::env::var_os("PATH").unwrap_or_default();
    for dir in beside.into_iter().chain(std::env::split_paths(&on_path)) {
        let (node, cli) = (dir.join("node.exe"), dir.join(r"node_modules\npm\bin\npm-cli.js"));
        if node.is_file() && cli.is_file() {
            let mut cmd = std::process::Command::new(node);
            cmd.arg(cli);
            return cmd;
        }
    }
    // Not there: starting it says so.
    std::process::Command::new("npm")
}

pub fn words(l: Lang) -> Words {
    Words {
        here: l.pick("在这台电脑上", "on this computer"),
        trash: l.pick("回收站", "Recycle Bin"),
        put_back: l.pick("在回收站里右键「还原」", "use Restore in the Recycle Bin"),
        restorable: l.pick("能在回收站里还原", "can be restored from there"),
        installers: l.pick(".exe、.msi", ".exe, .msi"),
        // `where` alone is another command in PowerShell.
        find_programs: "where.exe",
        print_clipboard: "powershell -NoProfile -Command Get-Clipboard",
    }
}

pub fn command_line(program: &Path, args: &str) -> String {
    spelling::command_line(&program.written(), short(program).as_deref(), args)
}

/// `path` by the short names (8.3) its folders have; none on a drive that keeps none.
fn short(path: &Path) -> Option<String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: no buffer yet: only how long it has to be is asked.
    let long = unsafe { GetShortPathNameW(path.as_ptr(), std::ptr::null_mut(), 0) };
    let mut out = vec![0u16; long as usize];
    // SAFETY: the buffer is as long as is said.
    let written = unsafe { GetShortPathNameW(path.as_ptr(), out.as_mut_ptr(), long) };
    (0 < written && written < long).then(|| String::from_utf16_lossy(&out[..written as usize]))
}

pub fn same_var(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// A path without the `\\?\` that marks one as taken literally.
pub fn plain(real: PathBuf) -> PathBuf {
    let Some(rest) = real.to_str().and_then(|p| p.strip_prefix(r"\\?\")) else { return real };
    match rest.strip_prefix(r"UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => rest.into(),
    }
}

/// `target` in full, as seen from the folder the link `at` is in.
fn from_link(at: &Path, target: &Path) -> io::Result<PathBuf> {
    std::path::absolute(at.parent().unwrap_or(Path::new("")).join(target)).map(plain)
}

pub fn link(target: &Path, at: &Path) -> io::Result<()> {
    let whole = from_link(at, target)?;
    if whole.is_dir() {
        return junction(&whole, at);
    }
    match std::os::windows::fs::symlink_file(target, at) {
        // An account that is no administrator, with Windows' developer mode off.
        Err(e) if e.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD as i32) => std::fs::hard_link(&whole, at),
        made => made,
    }
}

pub fn leads_to(at: &Path, target: &Path) -> bool {
    let Ok(about) = std::fs::symlink_metadata(at) else { return false };
    let Ok(whole) = from_link(at, target) else { return false };
    if about.file_type().is_symlink() {
        return std::fs::read_link(at).and_then(|to| from_link(at, &to)).is_ok_and(|to| to == whole);
    }
    // A hard link: the same file by another name.
    at != whole && about.is_file() && identity(at).is_ok_and(|a| identity(&whole).is_ok_and(|b| a == b))
}

/// A link to a folder goes as a folder does.
pub fn remove_link(at: &Path) -> io::Result<()> {
    if is_folders_link(&std::fs::symlink_metadata(at)?) { std::fs::remove_dir(at) } else { remove_file(at) }
}

fn is_folders_link(of: &Metadata) -> bool {
    of.file_type().is_symlink() && std::os::windows::fs::FileTypeExt::is_symlink_dir(&of.file_type())
}

/// A folder's link is not renamed over another, but one that is there is told where it leads from now on in one
/// step: nobody who follows it meanwhile finds none.
pub fn replace_link(new: &Path, at: &Path) -> io::Result<()> {
    if [new, at].iter().all(|p| std::fs::symlink_metadata(p).is_ok_and(|m| is_folders_link(&m))) {
        lead(&std::fs::read_link(new).map(plain)?, at)?;
        return remove_link(new);
    }
    if std::fs::symlink_metadata(at).is_ok() {
        remove_link(at)?;
    }
    rename(new, at)
}

pub fn swap(new: &Path, old: &Path) -> io::Result<()> {
    let mut name = old.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".swap-{}", crate::util::now_ms()));
    let aside = old.with_file_name(name);
    // At once or not at all: whoever calls holds sessions off meanwhile, and waits between the tries (`once_free`).
    std::fs::rename(old, &aside)?;
    if let Err(err) = rename(new, old) {
        rename(&aside, old)?;
        return Err(err);
    }
    if let Err(err) = rename(&aside, new) {
        rename(old, new)?;
        rename(&aside, old)?;
        return Err(err);
    }
    Ok(())
}

pub fn set_mode(_: &Path, _: u32) -> io::Result<()> {
    Ok(())
}

pub fn is_executable(_: &Metadata) -> bool {
    false
}

/// Windows writes out only what is open to write, a folder too.
pub fn on_disk(file: &Path) -> io::Result<()> {
    for written in [Some(file), file.parent()].into_iter().flatten() {
        OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(written)?.sync_all()?;
    }
    Ok(())
}

pub fn file_number(path: &Path) -> io::Result<i64> {
    Ok(identity(path)?.1 as i64)
}

pub fn open_at_once(path: &Path) -> io::Result<File> {
    File::open(path)
}

pub fn path_of(file: &File) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut name = vec![0u16; 512];
    loop {
        // SAFETY: the handle is open for as long as `file` is, and `name` is as long as is said.
        let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), name.as_mut_ptr(), name.len() as u32, 0) };
        match n as usize {
            0 => return Err(io::Error::last_os_error()),
            // Too short: how long it has to be.
            n if n >= name.len() => name.resize(n + 1, 0),
            n => return Ok(plain(std::ffi::OsString::from_wide(&name[..n]).into())),
        }
    }
}

/// The mark a browser puts on what it downloads: beside the file's content, that it came from the internet.
pub fn mark_downloaded(file: &Path) -> io::Result<()> {
    let mut beside = file.as_os_str().to_owned();
    beside.push(":Zone.Identifier");
    std::fs::write(beside, "[ZoneTransfer]\r\nZoneId=3\r\n")
}

pub fn names_of(file: &File) -> io::Result<u64> {
    Ok(about(file)?.nNumberOfLinks.into())
}

/// Which file `at` is, links followed: its volume, and its number there.
fn identity(at: &Path) -> io::Result<(u32, u64)> {
    let a = about(&OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(at)?)?;
    Ok((a.dwVolumeSerialNumber, u64::from(a.nFileIndexHigh) << 32 | u64::from(a.nFileIndexLow)))
}

fn about(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for as long as `file` is, and `info` is of the type asked for.
    done(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) })?;
    Ok(info)
}

/// What a call of the system answered, 0 for an error it then tells.
fn done(answer: i32) -> io::Result<()> {
    if answer == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// The byte locked is far past the file's end: nobody can read what a lock covers, and the app reads the
/// pid in it.
pub fn lock(file: &File) -> io::Result<bool> {
    let mut at = OVERLAPPED::default();
    at.Anonymous.Anonymous.OffsetHigh = 1;
    let flags = LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY;
    // SAFETY: the handle is open for as long as `file` is; the call returns at once, so `at` outlives it.
    match done(unsafe { LockFileEx(file.as_raw_handle(), flags, 0, 1, 0, &mut at) }) {
        Err(e) if e.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32) => Ok(false),
        answer => answer.map(|()| true),
    }
}

pub fn copy_program(from: &Path, to: &Path) -> io::Result<()> {
    let within = std::fs::read_dir(from)?;
    std::fs::create_dir(to)?;
    for e in within {
        let e = e?;
        let at = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_program(&e.path(), &at)?;
        } else {
            std::fs::copy(e.path(), at)?;
        }
    }
    Ok(())
}

pub fn network_addresses() -> Vec<(String, IpAddr)> {
    vec![]
}

/// A junction at `at` to the folder `target`, given in full: what an account that is no administrator may make
/// too. There is no call for it: an empty folder is made, and told where it leads.
fn junction(target: &Path, at: &Path) -> io::Result<()> {
    std::fs::create_dir(at)?;
    lead(target, at).inspect_err(|_| {
        // An empty folder is no link; the error says why there is none.
        let _ = std::fs::remove_dir(at);
    })
}

/// Make `at`, an empty folder or a junction, a junction to `target` (`REPARSE_DATA_BUFFER`, its mount point form).
fn lead(target: &Path, at: &Path) -> io::Result<()> {
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    let shown: Vec<u16> = target.as_os_str().encode_wide().collect();
    let followed: Vec<u16> = r"\??\".encode_utf16().chain(shown.iter().copied()).collect();
    let size = |units: usize| {
        u16::try_from(units * 2).map_err(|_| io::Error::new(io::ErrorKind::InvalidFilename, "the path is too long"))
    };
    let names = size(followed.len() + 1 + shown.len() + 1)?;
    let mut data = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
    // Of what follows the header (8), then where in the names each starts and how long it is.
    for n in [8 + names, 0, 0, size(followed.len())?, size(followed.len() + 1)?, size(shown.len())?] {
        data.extend(n.to_le_bytes());
    }
    for unit in followed.iter().chain(&[0]).chain(&shown).chain(&[0]) {
        data.extend(unit.to_le_bytes());
    }
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let folder = OpenOptions::new().write(true).custom_flags(flags).open(at)?;
    let mut written = 0;
    // SAFETY: the handle is open for as long as `folder` is, and `data` is read for its own length.
    done(unsafe {
        DeviceIoControl(
            folder.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            data.as_ptr().cast(),
            data.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut written,
            std::ptr::null_mut(),
        )
    })
}
