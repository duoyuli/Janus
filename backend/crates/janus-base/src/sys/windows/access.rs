//! Whom a file or folder on Windows lets in: this account, the system and the administrators, by an access list
//! of its own that takes nothing from the folder above. Those two are no way in that is not there anyway: they
//! can take any file over, as root can on a Mac. Left out, they would only have the system's own services,
//! a backup say, fail here.
//!
//! An open folder is no obstacle to what is in it: Windows lets every account pass through a folder it
//! may not list. So each file has a list that says so, its own or one handed down.

use super::{done, names_of};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, Prefix};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    SetKernelObjectSecurity, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, READ_CONTROL, WRITE_DAC,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// The entries of such a list in the system's notation, each marked `flags`: in the order a home folder has them.
fn entries(flags: &str, account: &str) -> String {
    ["SY", "BA", account].map(|who| format!("(A;{flags};FA;;;{who})")).concat()
}

/// Let no other person's account into `dir` and what is in it now or comes later. Links in it are left as they
/// are, and so are files with another name elsewhere: those are the person's own, lent to an agent.
pub fn owner_only(dir: &Path) -> io::Result<()> {
    let account = this_account()?;
    let own = List::parse(&format!("D:P{}", entries("OICI", &account)))?;
    let rules = own.rules()?;
    if List::of(dir)?.rules()? == rules {
        return Ok(());
    }
    // What is in it first: cut short, the folder is not as it should be yet, and all of it is done again.
    hand_down(dir, &account)?;
    own.give(dir)?;
    // A disk without access lists (FAT) takes one without an error, and keeps nothing.
    if List::of(dir)?.rules()? != rules {
        let why = format!("{} 所在的磁盘不能限制谁读得到里面的文件，请换到 NTFS 格式的磁盘", dir.display());
        return Err(io::Error::new(io::ErrorKind::Unsupported, why));
    }
    Ok(())
}

/// Give everything in `dir` the list it would have been made with in a folder closed like that.
fn hand_down(dir: &Path, account: &str) -> io::Result<()> {
    let file = List::parse(&format!("D:ARAI{}", entries("ID", account)))?;
    let folder = List::parse(&format!("D:ARAI{}", entries("OICIID", account)))?;
    let own = [
        List::parse(&format!("D:P{}", entries("", account)))?.rules()?,
        List::parse(&format!("D:P{}", entries("OICI", account)))?.rules()?,
        file.rules()?,
        folder.rules()?,
    ];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let (kind, at) = (entry.file_type()?, entry.path());
            if kind.is_symlink() {
                continue;
            }
            if !own.contains(&List::of(&at)?.rules()?) {
                if kind.is_file() && names_of(&open(&at, 0)?)? > 1 {
                    continue;
                }
                if kind.is_dir() { &folder } else { &file }.give(&at)?;
            }
            if kind.is_dir() {
                todo.push(at);
            }
        }
    }
    Ok(())
}

/// Make the file `path`, not there yet, closed to other people's accounts from the moment it exists.
pub fn create_private(path: &Path) -> io::Result<File> {
    let own = List::parse(&format!("D:P{}", entries("", &this_account()?)))?;
    let name = wide(&literal(path)?);
    let given = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: own.0,
        bInheritHandle: 0,
    };
    // As the standard library opens one: others may read, write and rename it meanwhile.
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: `name` ends with a 0, `given` and the list in it outlive the call, and the handle is checked
    // before it is owned.
    unsafe {
        let made = CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            share,
            &given,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if made == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from(OwnedHandle::from_raw_handle(made)))
    }
}

/// `path` in full and marked to be taken as it is, which lets it be longer than 260 characters: the
/// standard library does the same for the calls it makes.
fn literal(path: &Path) -> io::Result<std::ffi::OsString> {
    let whole = std::path::absolute(path)?;
    let start = match whole.components().next() {
        Some(Component::Prefix(start)) => start.kind(),
        _ => return Ok(whole.into_os_string()),
    };
    let (mark, rest) = match start {
        Prefix::Disk(_) => (r"\\?\", 0),
        // `\\server\share` becomes `\\?\UNC\server\share`.
        Prefix::UNC(..) => (r"\\?\UNC", 1),
        _ => return Ok(whole.into_os_string()),
    };
    let units: Vec<u16> = whole.as_os_str().encode_wide().skip(rest).collect();
    let mut out = std::ffi::OsString::from(mark);
    out.push(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&units));
    Ok(out)
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The text a system call left at `at`, up to its 0, freed.
///
/// # Safety
/// `at` is text ending with a 0 that the system allocated for the caller to free.
unsafe fn taken(at: *mut u16) -> String {
    // SAFETY: as asked of the caller.
    unsafe {
        let long = (0..).take_while(|i| *at.add(*i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(at, long));
        LocalFree(at.cast());
        text
    }
}

/// Open `at`, a file or a folder, for no more than `right`; what others do with it does not matter to that.
fn open(at: &Path, right: u32) -> io::Result<File> {
    OpenOptions::new().access_mode(right).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(at)
}

/// The account this process runs as, by its number (`S-1-5-21-…`).
fn this_account() -> io::Result<String> {
    // SAFETY: the token is checked before it is owned; the answer is as long as the system asked for and
    // aligned for what it holds, a `TOKEN_USER` whose SID points into it.
    unsafe {
        let mut token = null_mut();
        done(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        let token = OwnedHandle::from_raw_handle(token);
        let mut long = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut long);
        let mut answer = vec![0u64; (long as usize).div_ceil(8)];
        let room = answer.as_mut_ptr().cast();
        done(GetTokenInformation(token.as_raw_handle(), TokenUser, room, long, &mut long))?;
        let mut text = null_mut();
        done(ConvertSidToStringSidW((*answer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text))?;
        Ok(taken(text))
    }
}

/// An access list (a security descriptor with nothing else in it), allocated by the system.
struct List(PSECURITY_DESCRIPTOR);

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the system allocated it for this one to free.
        unsafe { LocalFree(self.0) };
    }
}

impl List {
    /// The list `text` describes, in the system's own notation (SDDL): `D:P(…)` takes nothing from the folder
    /// above, `(A;OICI;FA;;;who)` allows everything, handed down to files and folders, `ID` came that way.
    fn parse(text: &str) -> io::Result<List> {
        let text = wide(text.as_ref());
        let mut list = null_mut();
        // SAFETY: `text` ends with a 0; the list is freed by `List`.
        done(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &mut list, null_mut())
        })?;
        Ok(List(list))
    }

    /// The list `at` has, in the same notation read back.
    fn of(at: &Path) -> io::Result<Read> {
        let file = open(at, READ_CONTROL)?;
        let mut long = 0;
        // SAFETY: the handle is open for as long as `file` is; the first call only says how long the answer is.
        unsafe {
            GetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, null_mut(), 0, &mut long);
            let mut answer = vec![0u64; (long as usize).div_ceil(8)];
            let room = answer.as_mut_ptr().cast();
            done(GetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, room, long, &mut long))?;
            Ok(Read(answer))
        }
    }

    fn rules(&self) -> io::Result<Rules> {
        // SAFETY: the list is one the system made, and lives as long as `self`.
        unsafe { rules(self.0) }
    }

    /// Give `at` this list in place of its own. What is in a folder is not touched.
    fn give(&self, at: &Path) -> io::Result<()> {
        let file = open(at, READ_CONTROL | WRITE_DAC)?;
        // SAFETY: the handle is open for as long as `file` is, and the list lives as long as `self`.
        done(unsafe { SetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, self.0) })
    }
}

/// A list read from a file.
struct Read(Vec<u64>);

impl Read {
    fn rules(&self) -> io::Result<Rules> {
        // SAFETY: the system filled it with a list, and it lives as long as `self`.
        unsafe { rules(self.0.as_ptr().cast_mut().cast()) }
    }
}

/// Whom a list lets in, to compare: whether it takes nothing from the folder above, and its entries.
#[derive(Debug, PartialEq)]
struct Rules {
    alone: bool,
    entries: String,
}

/// # Safety
/// `list` is a security descriptor.
unsafe fn rules(list: PSECURITY_DESCRIPTOR) -> io::Result<Rules> {
    let mut text = null_mut();
    // SAFETY: as asked of the caller; the text is taken once.
    let text = unsafe {
        done(ConvertSecurityDescriptorToStringSecurityDescriptorW(
            list,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            null_mut(),
        ))?;
        taken(text)
    };
    let (flags, entries) = text.split_at(text.find('(').unwrap_or(text.len()));
    Ok(Rules { alone: flags.contains('P'), entries: entries.to_string() })
}

#[cfg(test)]
mod tests {
    use crate::sys::{create_private, link, owner_only};
    use crate::testkit::scratch;
    use crate::testkit::system::{is_owner_only, let_others_in, lets_others_in};
    use std::io::Write;

    /// A folder others could read, with all it holds, is closed to them; what its links lead to, and a file
    /// that has another name outside, is left as it was. Afterwards, what is made in it is closed too.
    #[test]
    fn an_open_folder_is_closed_with_what_is_in_it() {
        let d = scratch::dir("sys_access");
        let (home, outside) = (d.join("home 用户"), d.join("outside"));
        std::fs::create_dir_all(home.join("deep/er")).unwrap();
        std::fs::create_dir(&outside).unwrap();
        let_others_in(&d);
        for at in [home.join("key"), home.join("deep/er/key"), outside.join("theirs"), outside.join("lent")] {
            std::fs::write(at, "k").unwrap();
        }
        link(&outside, home.join("deep/link")).unwrap();
        std::fs::hard_link(outside.join("lent"), home.join("lent")).unwrap();
        for at in ["key", "deep", "deep/er/key"] {
            assert!(lets_others_in(&home.join(at)), "{at} is open to start with");
        }
        owner_only(&home).unwrap();
        assert!(is_owner_only(&home));
        std::fs::write(home.join("deep/er/later"), "k").unwrap();
        std::fs::create_dir(home.join("later")).unwrap();
        for at in ["key", "deep", "deep/er", "deep/er/key", "deep/er/later", "later"] {
            assert!(!lets_others_in(&home.join(at)), "{at}");
        }
        for at in [&outside, &outside.join("theirs"), &outside.join("lent")] {
            assert!(lets_others_in(at), "{} is not Janus's to close", at.display());
        }
        // One let in afterwards is shut out again.
        let_others_in(&home);
        assert!(lets_others_in(&home.join("key")));
        owner_only(&home).unwrap();
        assert!(is_owner_only(&home) && !lets_others_in(&home.join("key")));
    }

    /// A file is closed from the moment it is made, in a folder that hands down otherwise, however long
    /// its path; one that is there is not taken for it.
    #[test]
    fn a_private_file_is_made_closed() {
        let d = scratch::dir("sys_private");
        let_others_in(&d);
        let deep = d.join("n".repeat(120)).join("m".repeat(120));
        std::fs::create_dir_all(&deep).unwrap();
        for at in [d.join("key"), deep.join("key")] {
            let mut file = create_private(&at).unwrap();
            assert!(is_owner_only(&at), "before a byte is written");
            file.write_all(b"k").unwrap();
            assert_eq!(std::fs::read_to_string(&at).unwrap(), "k");
            assert_eq!(create_private(&at).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        }
    }
}
