//! `sys` on Windows.

pub mod process;

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::net::IpAddr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_PRIVILEGE_NOT_HELD};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, GetFileInformationByHandle,
    LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
};
use windows_sys::Win32::System::IO::{DeviceIoControl, OVERLAPPED};

/// Not `HOME`, which Git Bash sets in a form of its own.
pub const HOME_VAR: &str = "USERPROFILE";
/// `HOME` as well: git, ssh and the programs that came from Unix read it first.
pub const HOME_VARS: &[&str] = &["HOME", "USERPROFILE"];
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
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
];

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
    let about = std::fs::symlink_metadata(at)?;
    let folder =
        about.file_type().is_symlink() && std::os::windows::fs::FileTypeExt::is_symlink_dir(&about.file_type());
    if folder { std::fs::remove_dir(at) } else { std::fs::remove_file(at) }
}

pub fn replace_link(new: &Path, at: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(at).is_ok() {
        remove_link(at)?;
    }
    std::fs::rename(new, at)
}

pub fn swap(new: &Path, old: &Path) -> io::Result<()> {
    let mut name = old.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".swap-{}", crate::util::now_ms()));
    let aside = old.with_file_name(name);
    std::fs::rename(old, &aside)?;
    if let Err(err) = std::fs::rename(new, old) {
        std::fs::rename(&aside, old)?;
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&aside, new) {
        std::fs::rename(old, new)?;
        std::fs::rename(&aside, old)?;
        return Err(err);
    }
    Ok(())
}

/// To do: an access list for this account alone, handed down to what is in the folder. Until then the
/// folder has the one it takes from the folder it is in.
pub fn owner_only(_: &Path) -> io::Result<()> {
    Ok(())
}

pub fn set_mode(_: &Path, _: u32) -> io::Result<()> {
    Ok(())
}

pub fn is_executable(_: &Metadata) -> bool {
    false
}

pub fn file_number(path: &Path) -> io::Result<i64> {
    Ok(identity(path)?.1 as i64)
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

pub fn trash(_: &Path) -> anyhow::Result<PathBuf> {
    anyhow::bail!("Windows 上还不能移到回收站")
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

/// Make the empty folder `at` a junction to `target` (`REPARSE_DATA_BUFFER`, its mount point form).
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
