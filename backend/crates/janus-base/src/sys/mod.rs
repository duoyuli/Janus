//! What Janus asks of the operating system that macOS and Windows answer differently, named by what it
//! is for: the one place that tells the two apart. Whoever needs such a thing calls it here, and
//! an architecture test (`only_sys_tells_systems_apart`) keeps `cfg(windows)`, `std::os::unix` and the
//! crates over the systems' own calls out of everything else. What a system cannot do is said, by an
//! error or by `Features`, never passed off as done.
//!
//! Starting and ending processes is `crate::process`, over `process` here.

mod features;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

// @project-doc docs/architecture/20261116-modules.md#systems
#[cfg(unix)]
use unix as imp;
#[cfg(windows)]
use windows as imp;

pub(crate) use imp::process;

pub use features::{Features, Os};

use crate::lang::Lang;
use std::fs::{File, Metadata};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable that names the person's home folder.
pub(crate) const HOME_VAR: &str = imp::HOME_VAR;

/// The variables of Janus's own environment a program needs to start or to find the others at all,
/// besides `PATH`, for one whose environment is built from nothing. None of them leads to the
/// person's files.
pub const PROGRAM_ENV: &[&str] = imp::PROGRAM_ENV;

/// Variables such a program is given with their values, before those of its own: on Windows, for what it
/// prints to be UTF-8 and its git to take long paths.
pub const PROGRAM_SETTINGS: &[(&str, &str)] = imp::PROGRAM_SETTINGS;

/// What tells a program that `home` is its home folder and `tmp` where its temporary files go.
pub fn home_env(home: &Path, tmp: &Path) -> Vec<(&'static str, PathBuf)> {
    imp::home_vars(home).into_iter().chain(imp::TMP_VARS.iter().map(|k| (*k, tmp.to_path_buf()))).collect()
}

/// What tells a program where, in its home folder `home`, its settings and its data go: the XDG folders on
/// macOS, the two of `AppData` on Windows. No XDG folder there: a tool that keeps its sign-in in
/// `AppData` (GitHub CLI) would look in that instead.
pub fn settings_env(home: &Path) -> Vec<(&'static str, PathBuf)> {
    imp::SETTINGS_VARS.iter().map(|(k, rel)| (*k, home.join(rel))).collect()
}

/// Files of the home folder a variable leads a program to, each with that variable: what the program writes is
/// then written to the file itself. For a file a link does not do for: on Windows `git config --global`
/// puts another in its place, which breaks a hard link. None on macOS, where a link holds.
/// Told by a variable, git reads this file alone: what the person has in `.config/git/config` besides is left out.
pub const NAMED_FILES: &[(&str, &str)] = imp::NAMED_FILES;

/// Whether an entry of a home folder is the system's own, no file of the person's: on Windows the
/// registry's files, which it keeps open, and links by old names (`My Documents`) that nobody may list.
pub fn is_systems_own(name: &str, of: &Metadata) -> bool {
    imp::is_systems_own(name, of)
}

/// The file name of the program `name`: `codex`, or `codex.exe`.
pub fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The file name of the start script `name`: a shell script has none of its own, a batch file `.cmd`.
pub fn script(name: &str) -> String {
    format!("{name}{}", imp::SCRIPT_SUFFIX)
}

/// What `command` starts, a name on `PATH` or a whole path, as a terminal finds it: on Windows with its ending,
/// `npx.cmd` for `npx`. As it is when there is none, and starting it says so.
pub fn found(command: &str) -> PathBuf {
    imp::found(command)
}

/// Where the program `name` is on `PATH`, if it is. On Windows a program of its own (`.exe`): not everything
/// that is given its path starts a batch file.
pub fn which(name: &str) -> Option<PathBuf> {
    imp::which(name)
}

/// npm, as it comes with `node` (a path, or a name on `PATH`). On Windows `npm` is a batch file, which is not
/// started by its name; the script it runs is, by the Node.js it stands beside.
pub fn npm(node: &str) -> std::process::Command {
    imp::npm(node)
}

/// Do `change`, again and again for a while as long as it fails for a file in use: on Windows a program that
/// was just ended holds its files a moment longer, and so does what scans new ones. macOS lets them
/// be moved and removed all the same.
pub fn once_free<T>(mut change: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let until = std::time::Instant::now() + FREE_WITHIN;
    loop {
        match change() {
            Err(err) if imp::is_in_use(&err) && std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// How long `once_free` waits: a program that was ended is gone well within it.
const FREE_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether two names are the same environment variable.
pub fn same_var(a: &str, b: &str) -> bool {
    imp::same_var(a, b)
}

/// A path with its links resolved.
pub trait RealPath {
    /// The path with every link on the way resolved, as programs and people write one. In place of the
    /// standard library's `canonicalize`, which `clippy.toml` turns away: on Windows that
    /// answers `\\?\C:\…`, which Node.js, git and cmd.exe do not take.
    fn real_path(&self) -> io::Result<PathBuf>;
}

impl RealPath for Path {
    // The one place that calls it.
    #[expect(clippy::disallowed_methods)]
    fn real_path(&self) -> io::Result<PathBuf> {
        self.canonicalize().map(imp::plain)
    }
}

/// A path in the one spelling `crate::paths` has for it; as it is on macOS, which has no other.
pub(crate) fn spelled(path: &str) -> String {
    imp::spelled(path)
}

/// The ways programs here write `folder`, a whole path that ends in a separator, besides its one spelling.
pub(crate) fn other_spellings(folder: &str) -> Vec<String> {
    imp::other_spellings(folder)
}

/// Whether the system lets a file be called `name`, which has no separator in it.
pub(crate) fn takes_name(name: &str) -> bool {
    imp::takes_name(name)
}

/// The characters no file name has here, as people are told.
pub(crate) const NOT_IN_A_NAME: &str = imp::NOT_IN_A_NAME;

/// What a program printed, as text: UTF-8 and, on Windows, line by line the system's own encoding (936
/// in a Chinese one) for what is not, as its older programs print.
pub fn decoded(bytes: &[u8]) -> String {
    imp::decoded(bytes)
}

/// Settings every `git` Janus runs is given, besides those of `crate::git::command`: on Windows, to
/// take paths over 260 characters, which a worktree in Janus home makes of a long one in the project.
pub(crate) const GIT_SETTINGS: &[&str] = imp::GIT_SETTINGS;

/// How long the person may take to sign in where Git asks them to in a window of its own; none where it has
/// no window.
pub(crate) const SIGN_IN_TIME: std::time::Duration = imp::SIGN_IN_TIME;

/// Make a link at `at` that leads to `target`, a file or a folder; a relative `target` is taken
/// from the folder `at` is in. No administrator is needed for either on any system, so on Windows
/// a link to a folder is a junction, and one to a file may have to be a hard link: it then stops
/// leading there once either side is replaced instead of written to (`leads_to` tells).
pub fn link(target: impl AsRef<Path>, at: impl AsRef<Path>) -> io::Result<()> {
    imp::link(target.as_ref(), at.as_ref())
}

/// Whether a link `link` made at `at` still leads to `target`, given as it was then.
pub fn leads_to(at: &Path, target: &Path) -> bool {
    imp::leads_to(at, target)
}

/// Take away the link at `at`; what it leads to stays.
pub fn remove_link(at: &Path) -> io::Result<()> {
    imp::remove_link(at)
}

/// Make the link at `at` lead to `target` from now on, whether or not there is one yet: at once, so whoever
/// looks finds the one or the other. (On Windows a link to a file is gone for a moment.)
pub fn lead_to(target: impl AsRef<Path>, at: &Path) -> io::Result<()> {
    let mut name = std::ffi::OsString::from(".");
    name.push(at.file_name().unwrap_or_default());
    name.push(format!("-{}", crate::util::now_ms()));
    let new = at.with_file_name(name);
    link(target, &new)?;
    imp::replace_link(&new, at).inspect_err(|_| {
        // The one in place stays; the new one is of no use.
        let _ = remove_link(&new);
    })
}

/// How often `through_link` reads again, and how long it waits between.
const LINK_TRIES: usize = 20;
const LINK_PAUSE: std::time::Duration = std::time::Duration::from_millis(1);

/// Read through a link that `lead_to` may point elsewhere meanwhile. Whoever is on it as it is replaced may get
/// "invalid argument", though the link was there all along: so did an Intel Mac with macOS 26.7, once in some hundred
/// to a thousand reads. One of Apple silicon with macOS 27.3 did not, and with macOS 26 none was tried. That error
/// alone is read again, some times. Any other, one that nothing is there above all, is the answer.
pub fn through_link<T>(read: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..LINK_TRIES {
        match read() {
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => std::thread::sleep(LINK_PAUSE),
            told => return told,
        }
    }
    read()
}

/// Move the file or folder `from` to `to`, over a file that is there. What another program has open cannot be
/// moved on Windows: there this waits for it (`once_free`), blocking the thread, and then
/// says so, with everything as it was. So do `remove_file` and `remove_dir_all`; on macOS each is the
/// standard library's. The service calls no other (`files_in_use_are_waited_for`).
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    imp::rename(from.as_ref(), to.as_ref())
}

/// Remove a file, as `rename` moves one.
pub fn remove_file(file: impl AsRef<Path>) -> io::Result<()> {
    imp::remove_file(file.as_ref())
}

/// Remove a folder with what is in it, as `rename` moves one: on Windows nothing in it goes while any of it is
/// in use.
pub fn remove_dir_all(dir: impl AsRef<Path>) -> io::Result<()> {
    imp::remove_dir_all(dir.as_ref())
}

/// Before another program (git) removes `dir`: wait as `remove_dir_all` does, so that it does not stop halfway.
/// Only for a folder of Janus's own that is to go: ended in the middle, it may leave it under another name.
/// Nothing on macOS, where what is in use can go.
pub fn wait_until_free(dir: &Path) -> io::Result<()> {
    imp::wait_until_free(dir)
}

/// Whether `file` can be replaced or removed at this moment, without waiting for it; the error says why not.
/// Always on macOS, as above.
pub fn file_is_free(file: &Path) -> io::Result<()> {
    imp::file_is_free(file)
}

/// Put folder `new` where `old` is and `old` where `new` was: at once on macOS; on Windows in three
/// renames, taken back when one fails, as the first does at once while a file in `old` is in use.
pub fn swap(new: &Path, old: &Path) -> io::Result<()> {
    imp::swap(new, old)
}

/// Let nobody but this account into the folder `dir`, where Janus keeps credentials or all its data, and so
/// into nothing in it; nobody but those who get into everything, that is: root, on Windows the system and
/// the administrators. An error where that cannot be: a disk that keeps no access list.
// @project-doc docs/operations/20261031-security.md#secrets
pub fn owner_only(dir: &Path) -> io::Result<()> {
    imp::owner_only(dir)
}

/// Make the file `path`, open to read and write, that lets in only whom `owner_only` does from the moment it is
/// there, whatever its folder is like; an error when there is one already.
pub fn create_private(path: &Path) -> io::Result<File> {
    imp::create_private(path)
}

/// Mark `file` as come from somebody else over the network, so the system asks before it opens it as a program.
pub fn mark_downloaded(file: &Path) -> io::Result<()> {
    imp::mark_downloaded(file)
}

/// Open the plain file at `path` to read, and say where the file opened is: every link on the way followed, as the
/// system has it of the open file, which does not change when something else is put at `path`. What is no plain file
/// is an error, and never waited on (a pipe nobody writes to).
pub fn open_plain(path: &Path) -> io::Result<(File, PathBuf)> {
    let plain = |of: Metadata| match of.is_file() {
        true => Ok(()),
        false => Err(io::Error::new(io::ErrorKind::InvalidInput, "不是一个普通文件")),
    };
    plain(std::fs::metadata(path)?)?;
    let file = imp::open_at_once(path)?;
    plain(file.metadata()?)?;
    let at = imp::path_of(&file)?;
    Ok((file, at))
}

/// Let `file` be run as a program. On Windows its name says that (`.exe`), and nothing is to do.
pub fn make_executable(file: &Path) -> io::Result<()> {
    imp::set_mode(file, 0o755)
}

/// Whether a file is marked as a program; none is on Windows, as git has it there.
pub fn is_executable(of: &Metadata) -> bool {
    imp::is_executable(of)
}

/// Give a file unpacked from an archive the permission bits recorded for it, on a system that has them.
pub fn keep_mode(file: &Path, mode: u32) -> io::Result<()> {
    imp::set_mode(file, mode)
}

/// See to it that `file`, just written, and its name in its folder outlast the power going out now.
pub fn on_disk(file: &Path) -> io::Result<()> {
    imp::on_disk(file)
}

/// A number that tells the file at `path` from another one put there in its place.
pub fn file_number(path: &Path) -> io::Result<i64> {
    imp::file_number(path)
}

/// How many names (hard links) an open file has.
pub fn names_of(file: &File) -> io::Result<u64> {
    imp::names_of(file)
}

/// Lock `file` for this process, until it ends, however it ends; `false` when another process has it. The
/// file can still be read meanwhile. A process this one starts does not keep the lock, not even
/// with a copy of the file's handle.
pub fn lock(file: &File) -> io::Result<bool> {
    imp::lock(file)
}

/// Who signed a program, once the system confirms that it is whole and that it trusts the certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The organization the certificate names. Others may go by the same name.
    pub organization: String,
    /// What the certificate is for, as object identifiers. One that Microsoft issued to a signer of its
    /// signing service carries a number of that signer's own, the same in each of their certificates, while the
    /// certificates change every few days.
    pub purposes: Vec<String>,
}

/// The signature in the program `file` itself (Authenticode); an error when there is none or it does not
/// hold. For Windows: a program of macOS is checked with `codesign`.
pub fn signature(file: &Path) -> io::Result<Signature> {
    imp::signature(file)
}

/// The programs that run now, by their files. One the system does not tell this account about is left out.
pub fn running_programs() -> io::Result<Vec<PathBuf>> {
    imp::running_programs()
}

/// Copy the folder `from`, a program with all that is in it, to `to`, which is not there yet: on
/// macOS with its links and permission bits, and without taking disk space where the disk can share it.
pub fn copy_program(from: &Path, to: &Path) -> io::Result<()> {
    imp::copy_program(from, to)
}

/// Move a file or folder to the person's Trash, on Windows the Recycle Bin; where it went. Nothing is ever
/// deleted for good instead: what the bin does not take stays, with an error.
pub fn trash(path: &Path) -> anyhow::Result<PathBuf> {
    imp::trash(path)
}

/// Put what `trash` moved to `went` at `to`, where nothing is.
pub fn put_back(went: &Path, to: &Path) -> io::Result<()> {
    imp::put_back(went, to)
}

/// What this system calls things, for text that names them to the person or to a model.
pub struct Words {
    /// 「在这台 Mac 上」.
    pub here: &'static str,
    /// The Trash, or the Recycle Bin.
    pub trash: &'static str,
    /// How the person takes something out of it themselves.
    pub put_back: &'static str,
    /// That they can, said of what went there.
    pub restorable: &'static str,
    /// How the installers a person downloads end.
    pub installers: &'static str,
    /// The command that finds the programs named after it, in any shell.
    pub find_programs: &'static str,
    /// The command that prints what is on the clipboard, in any shell.
    pub print_clipboard: &'static str,
}

pub fn words(l: Lang) -> Words {
    imp::words(l)
}

/// `program` with `args`, words any shell takes as they are, as a line for a terminal: whichever shell the person or
/// their agent has there runs it.
pub fn command_line(program: &Path, args: &str) -> String {
    imp::command_line(program, args)
}

/// The shell `in_terminal` runs a command in, by name, and what whoever writes one for it has to know about it, a
/// sentence or nothing.
pub fn terminal_shell(l: Lang) -> (String, &'static str) {
    (imp::terminal_shell(), imp::terminal_note(l))
}

/// `command` as the person would run it in a new terminal: their shell, its setup and their environment, with
/// `home` as their home folder and nothing of Janus's own. What it prints is read by `decoded`.
pub fn in_terminal(command: &str, home: &Path) -> io::Result<Command> {
    imp::in_terminal(command, home)
}

/// `command` in the system's plain shell, without anybody's setup: in `env`, or Janus's own environment, with
/// `home` as the home folder. What it prints is read by `decoded`.
pub fn in_shell(command: &str, home: &Path, env: Option<&[(String, String)]>) -> Command {
    imp::in_shell(command, home, env)
}

/// What a shell needs in an environment made for an agent to find its own commands without delay. Nothing on macOS.
pub fn shell_env() -> Vec<(String, String)> {
    imp::shell_env()
}

/// This machine's network addresses, each with the name of the interface it is on, of those that are up.
/// Not read on Windows yet: none.
pub fn network_addresses() -> Vec<(String, IpAddr)> {
    imp::network_addresses()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Written;
    use crate::testkit::scratch;

    /// A link to a folder and one to a file lead there, are told apart from others, and go without what
    /// they lead to; so does a folder with links in it.
    #[test]
    fn a_link_goes_and_what_it_leads_to_stays() {
        let d = scratch::dir("sys_links");
        let (home, sandbox) = (d.join("home 用户"), d.join("sandbox"));
        std::fs::create_dir_all(home.join("dir")).unwrap();
        std::fs::create_dir_all(&sandbox).unwrap();
        std::fs::write(home.join("dir/kept.txt"), "kept").unwrap();
        std::fs::write(home.join("file"), "kept").unwrap();
        let made = || {
            for name in ["dir", "file"] {
                link(home.join(name), sandbox.join(name)).unwrap();
            }
        };
        made();
        assert_eq!(std::fs::read_to_string(sandbox.join("dir/kept.txt")).unwrap(), "kept");
        std::fs::write(sandbox.join("file"), "both").unwrap();
        assert_eq!(std::fs::read_to_string(home.join("file")).unwrap(), "both");
        assert!(leads_to(&sandbox.join("dir"), &home.join("dir")));
        assert!(leads_to(&sandbox.join("file"), &home.join("file")));
        assert!(!leads_to(&sandbox.join("file"), &home.join("dir/kept.txt")));
        assert!(!leads_to(&home.join("dir"), &home.join("dir")), "the folder itself is no link");
        std::fs::remove_dir_all(&sandbox).unwrap();
        assert!(home.join("dir/kept.txt").is_file() && home.join("file").is_file());
        std::fs::create_dir_all(&sandbox).unwrap();
        made();
        remove_link(&sandbox.join("dir")).unwrap();
        remove_link(&sandbox.join("file")).unwrap();
        assert!(home.join("dir/kept.txt").is_file() && home.join("file").is_file());
        assert_eq!(std::fs::read_dir(&sandbox).unwrap().count(), 0);
    }

    /// `current` leads to one version after another, by a relative name, and nothing is left beside it.
    #[test]
    fn a_link_is_pointed_elsewhere() {
        let d = scratch::dir("sys_lead_to");
        for v in ["1.0", "2.0"] {
            std::fs::create_dir(d.join(v)).unwrap();
            lead_to(v, &d.join("current")).unwrap();
            assert_eq!(d.join("current").real_path().unwrap(), d.join(v).real_path().unwrap());
        }
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3);
    }

    /// Who follows a link to a folder while it is pointed elsewhere always finds one of the two.
    #[test]
    fn a_link_is_never_missing_while_it_is_pointed_elsewhere() {
        let d = scratch::dir("sys_lead_to_at_once");
        for v in ["1.0", "2.0"] {
            std::fs::create_dir(d.join(v)).unwrap();
            std::fs::write(d.join(v).join("which"), v).unwrap();
        }
        let current = d.join("current");
        lead_to("1.0", &current).unwrap();
        std::thread::scope(|s| {
            let turning = s.spawn(|| {
                for i in 0..200 {
                    lead_to(["1.0", "2.0"][i % 2], &current).unwrap();
                }
            });
            while !turning.is_finished() {
                through_link(|| std::fs::read_to_string(current.join("which"))).unwrap();
                through_link(|| current.real_path()).unwrap();
                through_link(|| std::fs::read_link(&current)).unwrap();
            }
        });
    }

    /// Only the error of a link being replaced is read again, and not for ever.
    #[test]
    fn a_link_being_replaced_is_read_again() {
        let tried = std::cell::Cell::new(0);
        let read = |wrong: usize, kind: io::ErrorKind| {
            tried.set(0);
            through_link(|| {
                tried.set(tried.get() + 1);
                if tried.get() <= wrong { Err(io::Error::from(kind)) } else { Ok(()) }
            })
        };
        read(3, io::ErrorKind::InvalidInput).unwrap();
        assert_eq!(tried.get(), 4);
        assert_eq!(read(usize::MAX, io::ErrorKind::InvalidInput).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(tried.get(), LINK_TRIES);
        // What is not there is not waited for.
        assert_eq!(read(usize::MAX, io::ErrorKind::NotFound).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(tried.get(), 1);
    }

    /// npm answers, started with the Node.js on the path and with that one by its full path.
    #[test]
    fn npm_starts_by_its_node() {
        use crate::process::Start;
        let run = |cmd: &mut std::process::Command| {
            let out = cmd.start_output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let whole = run(std::process::Command::new("node").args(["-p", "process.execPath"]));
        let version = run(npm("node").arg("--version"));
        assert!(version.contains('.'), "{version}");
        assert_eq!(run(npm(&whole).arg("--version")), version);
    }

    /// A folder whose file a program still holds is moved once the program lets go. (Windows refuses it until
    /// then; macOS never does.)
    #[test]
    fn a_folder_in_use_is_moved_once_it_is_free() {
        let d = scratch::dir("sys_once_free");
        std::fs::create_dir(d.join("old")).unwrap();
        std::fs::write(d.join("old/program"), "").unwrap();
        let held = File::open(d.join("old/program")).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                drop(held);
            });
            once_free(|| std::fs::rename(d.join("old"), d.join("new"))).unwrap();
        });
        assert!(d.join("new/program").is_file());
        assert!(once_free(|| std::fs::rename(d.join("old"), d.join("new"))).is_err(), "what is not there is no wait");
    }

    /// Two folders change places with what is in them.
    #[test]
    fn two_folders_change_places() {
        let d = scratch::dir("sys_swap");
        for v in ["new", "old"] {
            std::fs::create_dir(d.join(v)).unwrap();
            std::fs::write(d.join(v).join("which"), v).unwrap();
        }
        swap(&d.join("new"), &d.join("old")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("old/which")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(d.join("new/which")).unwrap(), "old");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        assert!(swap(&d.join("missing"), &d.join("old")).is_err());
        assert_eq!(std::fs::read_to_string(d.join("old/which")).unwrap(), "new", "one that fails changes nothing");
    }

    /// What a program has open or works in goes once the program is done, and until then all of it stays.
    #[test]
    fn what_is_in_use_goes_once_it_is_let_go() {
        use crate::process::Start;
        let d = scratch::dir("sys_in_use");
        let full = |name: &str| {
            let dir = d.join(name);
            std::fs::create_dir_all(dir.join("deep")).unwrap();
            for at in ["a", "deep/b"] {
                std::fs::write(dir.join(at), "kept").unwrap();
            }
            dir
        };
        let working_in = |dir: &Path, secs: &str| {
            let mut other = std::process::Command::new("python3");
            other.args(["-c", "import sys, time; print(1, flush=True); time.sleep(float(sys.argv[1]))", secs]);
            let mut other = other.current_dir(dir).stdout(std::process::Stdio::piped()).start().unwrap();
            let mut said = [0];
            std::io::Read::read_exact(other.stdout.as_mut().unwrap(), &mut said).unwrap();
            other
        };
        for act in [|dir: &Path| remove_dir_all(dir), |dir: &Path| rename(dir, dir.with_extension("moved"))] {
            let dir = full("left");
            let mut other = working_in(&dir.join("deep"), "1");
            act(&dir).unwrap();
            assert!(!dir.exists());
            other.wait().unwrap();
        }
        assert_eq!(std::fs::read_to_string(d.join("left.moved/deep/b")).unwrap(), "kept");
        if Os::HERE == Os::Windows {
            let dir = full("held");
            let mut other = working_in(&dir.join("deep"), "60");
            for failed in [remove_dir_all(&dir), rename(&dir, d.join("elsewhere"))] {
                let why = failed.unwrap_err().to_string();
                assert!(why.contains("正被别的程序使用"), "{why}");
            }
            assert!(dir.join("a").is_file() && dir.join("deep/b").is_file() && !d.join("elsewhere").exists());
            other.kill().unwrap();
            other.wait().unwrap();
            remove_dir_all(&dir).unwrap();
            let (new, old) = (d.join("page.md.tmp"), d.join("page.md"));
            for file in [&new, &old] {
                std::fs::write(file, "kept").unwrap();
            }
            let held = crate::testkit::system::hold(&old);
            let why = rename(&new, &old).unwrap_err().to_string();
            assert!(why.starts_with(&format!("{} 正被", old.display())), "the file somebody has open is named: {why}");
            drop(held);
            rename(&new, &old).unwrap();
            remove_file(&old).unwrap();
        }
        let names: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["left.moved"], "nothing is left aside");
        let gone = remove_dir_all(d.join("missing")).unwrap_err();
        assert_eq!(gone.kind(), io::ErrorKind::NotFound);
    }

    /// Another file in the same place has another number; a second name of one is counted.
    #[test]
    fn a_file_is_told_from_the_next_one_there() {
        let d = scratch::dir("sys_files");
        let at = d.join("db");
        std::fs::write(&at, "a").unwrap();
        let (first, open) = (file_number(&at).unwrap(), File::open(&at).unwrap());
        assert_eq!((names_of(&open).unwrap(), file_number(&at).unwrap()), (1, first));
        std::fs::hard_link(&at, d.join("again")).unwrap();
        assert_eq!(names_of(&open).unwrap(), 2);
        std::fs::write(d.join("next"), "b").unwrap();
        assert_ne!(file_number(&d.join("next")).unwrap(), first);
    }

    /// Where an open file is, whatever led to it, and whatever is put in its place after.
    #[test]
    fn an_open_file_says_where_it_is() {
        let d = scratch::dir("sys_open_plain").real_path().unwrap();
        std::fs::create_dir_all(d.join("kept")).unwrap();
        std::fs::write(d.join("kept/a.txt"), "first").unwrap();
        for (named, through) in [("file", "kept/a.txt"), ("folder", "kept")] {
            link(d.join(through), d.join(named)).unwrap();
        }
        // A link to a file may have to be a second name of it, and is then where it is itself.
        let linked = d.join("file").is_symlink();
        for at in ["kept/a.txt", "file", "folder/a.txt", "kept/../folder/a.txt"] {
            if at == "file" && !linked {
                continue;
            }
            assert_eq!(open_plain(&d.join(at)).unwrap().1, d.join("kept/a.txt"), "{at}");
        }
        let (mut open, at) = open_plain(&d.join("folder/a.txt")).unwrap();
        remove_link(&d.join("folder")).unwrap();
        std::fs::create_dir(d.join("folder")).unwrap();
        std::fs::write(d.join("folder/a.txt"), "second").unwrap();
        let mut said = String::new();
        std::io::Read::read_to_string(&mut open, &mut said).unwrap();
        assert_eq!((said.as_str(), at), ("first", d.join("kept/a.txt")));
        assert!(open_plain(&d).is_err() && open_plain(&d.join("none")).is_err());
    }

    /// This test is among the programs that run, and a folder is copied with what is in it.
    #[test]
    fn a_program_is_seen_running_and_copied() {
        let me = std::env::current_exe().unwrap().real_path().unwrap();
        let running = running_programs().unwrap();
        assert!(running.iter().any(|p| p.real_path().is_ok_and(|p| p == me)), "{} is not in {running:?}", me.display());
        let d = scratch::dir("sys_copy_program");
        std::fs::create_dir_all(d.join("a/in 里")).unwrap();
        std::fs::write(d.join("a/in 里/file"), "kept").unwrap();
        copy_program(&d.join("a"), &d.join("b")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("b/in 里/file")).unwrap(), "kept");
        assert!(copy_program(&d.join("missing"), &d.join("c")).is_err());
    }

    /// A real path is one other programs take.
    #[test]
    fn a_real_path_is_written_plainly() {
        let d = scratch::dir("sys_real_path");
        let real = d.real_path().unwrap();
        assert!(real.is_dir() && !real.written().starts_with(r"\\?\"), "{}", real.display());
        assert!(d.join("missing").real_path().is_err());
    }
}
