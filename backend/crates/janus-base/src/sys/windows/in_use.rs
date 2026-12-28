//! Files and folders another program has open. Windows refuses to move or remove one until it is let go,
//! which for a program just ended, or one that looks at every new file (a virus scanner, the search
//! index), is a moment later: so each is tried again for a while, and past that said as it is.

use crate::sys::once_free;
use std::fs::OpenOptions;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_DELETE_PENDING, ERROR_DIR_NOT_EMPTY, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    ERROR_USER_MAPPED_FILE,
};
use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // Onto a folder with something in it Windows answers as for one in use, and waiting changes nothing.
    let taken = || to.is_dir();
    // Over another file it is that one somebody has open: the new one is Janus's own, and its name says nothing.
    let at = if to.is_file() { to } else { from };
    patiently(at, taken, || std::fs::rename(from, to))
}

pub fn remove_file(file: &Path) -> io::Result<()> {
    patiently(file, || file.is_dir(), || std::fs::remove_file(file))
}

pub fn remove_dir_all(dir: &Path) -> io::Result<()> {
    wait_until_free(dir)?;
    patiently(dir, || false, || std::fs::remove_dir_all(dir))
}

/// A file is free once it can be opened to be deleted. A folder is while nothing in it is open and no program
/// works in it, and only then does Windows move it: so it is moved aside and back, and nothing in it is
/// touched when it is not.
pub fn wait_until_free(dir: &Path) -> io::Result<()> {
    if !std::fs::symlink_metadata(dir)?.is_dir() {
        return patiently(dir, || false, || file_is_free(dir));
    }
    let mut name = std::ffi::OsString::from(".");
    name.push(dir.file_name().unwrap_or_default());
    name.push(format!(".moving-{}", crate::util::now_ms()));
    let aside = dir.with_file_name(name);
    rename(dir, &aside)?;
    // Janus ended right here leaves the folder under that name, whole: next to it, with its own name in it. That is
    // accepted, for the two renames follow each other at once and Janus was about to remove it.
    back(&aside, dir)
}

pub fn file_is_free(file: &Path) -> io::Result<()> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    OpenOptions::new().access_mode(DELETE).custom_flags(flags).open(file).map(drop)
}

/// `aside` gets its name `dir` back, or it is said where the folder is now.
fn back(aside: &Path, dir: &Path) -> io::Result<()> {
    rename(aside, dir).map_err(|err| {
        let (now, was) = (aside.display(), dir.display());
        io::Error::new(
            err.kind(),
            format!("{was} 现在名叫 {now}，里面的东西都在，但改不回原来的名字，请手动改回：{err}"),
        )
    })
}

/// `act` on `at` until it is done, fails for another reason than being in use, or was waited for long enough;
/// `hopeless` says that what looks like being in use is not.
pub fn patiently<T>(at: &Path, hopeless: impl Fn() -> bool, act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    // Without its number the error is no longer one of a file in use.
    let or_give_up = |err: io::Error| if hopeless() { io::Error::new(err.kind(), err) } else { err };
    once_free(|| act().map_err(or_give_up)).map_err(|err| {
        if !is_in_use(&err) {
            return err;
        }
        // Windows says "access denied" of a folder somebody works in, which tells the person nothing.
        let why = format!("{} 正被别的程序使用，或者不允许改动：{err}", at.display());
        io::Error::new(err.kind(), why)
    })
}

pub fn is_in_use(err: &io::Error) -> bool {
    let Some(code) = err.raw_os_error() else { return false };
    [
        ERROR_ACCESS_DENIED,
        ERROR_SHARING_VIOLATION,
        ERROR_LOCK_VIOLATION,
        ERROR_USER_MAPPED_FILE,
        ERROR_DELETE_PENDING,
        // A folder whose last file is still going.
        ERROR_DIR_NOT_EMPTY,
    ]
    .contains(&(code as u32))
}

#[cfg(test)]
mod tests {
    use super::back;
    use crate::testkit::scratch;

    /// A folder that somebody opened between the two renames is not lost: the person is told both names.
    #[test]
    fn a_folder_left_aside_is_said_with_both_names() {
        let d = scratch::dir("sys_left_aside");
        let (aside, dir) = (d.join(".work.moving-1"), d.join("work"));
        std::fs::create_dir(&aside).unwrap();
        let held = std::fs::File::create(aside.join("open")).unwrap();
        let why = back(&aside, &dir).unwrap_err().to_string();
        for name in [&aside, &dir] {
            assert!(why.contains(&name.display().to_string()), "{why}");
        }
        assert!(aside.join("open").is_file() && !dir.exists());
        drop(held);
        back(&aside, &dir).unwrap();
        assert!(dir.join("open").is_file());
    }
}
