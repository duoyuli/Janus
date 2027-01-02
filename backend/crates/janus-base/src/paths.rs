//! How a path is written as text. The one place that decides it, for what Janus stores, serves and
//! tells agents:
//!
//! - a path from a folder (a project, a worktree, the home folder) is a name, its parts joined by `/`
//!   on every system, as git writes it (`src/main.rs`);
//! - a whole path is written as the system writes it (`/Users/me/app`, `C:\Users\me\app`), in one
//!   spelling, so that two of them are the same place when their text is.
//!
//! A path of Janus's own becomes text by `Written`; one that git, an agent or the person wrote is taken
//! in by `read`. Paths are told apart and cut as `Path`s, never as text. On macOS both leave a path as
//! it is.

use crate::sys;
use std::path::{Component, MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf, is_separator};

/// A path as text, in place of the standard library's `to_string_lossy`, which `clippy.toml` turns
/// away: on Windows that mixes `\` with the `/` of a name joined on.
// @project-doc docs/architecture/20261116-modules.md#paths
pub trait Written {
    /// This path as stored, served and shown: a whole one as the system writes it, any other as a name.
    fn written(&self) -> String;

    /// Its name from `folder`, when it is in there (or is it: empty); links are not looked at
    /// (`files::resolved_within` does).
    fn name_from(&self, folder: &Path) -> Option<String>;

    /// What `name` is in this folder, part by part, so that the path has one kind of separator.
    fn at(&self, name: &str) -> PathBuf;
}

impl Written for Path {
    // The one place that calls it.
    #[expect(clippy::disallowed_methods)]
    fn written(&self) -> String {
        read(&self.to_string_lossy())
    }

    fn name_from(&self, folder: &Path) -> Option<String> {
        self.strip_prefix(folder).ok().map(Written::written)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.join(name.replace('/', MAIN_SEPARATOR_STR))
    }
}

/// A path as git, an agent or the person wrote it, in Janus's own spelling (`Written::written`). On
/// Windows they write `C:\a`, `c:/a` and, from Git Bash, `/c/a` for one place.
pub fn read(text: &str) -> String {
    sys::spelled(text)
}

/// `text`, with paths in it or part of one, with `/` between their parts, also where JSON escaped them: to
/// look for a name in it.
pub fn slashed(text: &str) -> String {
    if MAIN_SEPARATOR == '/' { text.to_owned() } else { text.replace(r"\\", "/").replace(MAIN_SEPARATOR, "/") }
}

/// Whether `text` says where it is by itself: from the top of the disk, or from the home folder (`~`).
pub fn is_whole(text: &str) -> bool {
    text.starts_with(|c| c == '~' || is_separator(c)) || Path::new(text).is_absolute()
}

/// Path `rel` of the home folder `home`, as people write it on `os`: `~/.codex`, `C:\Users\name\.codex`.
pub fn said_on(os: sys::Os, home: &Path, rel: &str) -> String {
    match os {
        sys::Os::Macos => format!("~/{rel}"),
        sys::Os::Windows => home.at(rel).written(),
    }
}

/// Whether `path` is on another computer (`\\server\share\a.md`): only looking whether it is there signs the person
/// in to that computer.
pub fn is_elsewhere(path: &Path) -> bool {
    use std::path::Prefix;
    let Some(Component::Prefix(start)) = path.components().next() else { return false };
    !matches!(start.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
}

/// Whether `path` is `folder` or in it, on a disk that takes two cases, or two ways of writing an accent, for one: to
/// keep something from being read, never to let it.
pub fn is_under(path: &Path, folder: &Path) -> bool {
    use unicode_normalization::UnicodeNormalization;
    let plain = |p: &Path| p.written().nfc().collect::<String>().to_lowercase();
    Path::new(&plain(path)).starts_with(plain(folder))
}

/// Whether `name`, a path from a folder, stays in it: no `..`, and nothing that starts elsewhere.
pub fn stays_inside(name: &str) -> bool {
    Path::new(name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Whether `name` can be the name of one file or folder here.
pub fn is_file_name(name: &str) -> bool {
    let one = !matches!(name, "" | "." | "..") && !name.contains(|c: char| is_separator(c) || c.is_control());
    one && sys::takes_name(name)
}

/// Whether Windows takes `name` for a file: some characters, some endings and the names of devices are its
/// own. Asked on every system of a file that goes to the person's other computers.
pub fn windows_takes(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let port = |of: &str| stem.strip_prefix(of).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !name.ends_with(['.', ' '])
        && !DEVICES.contains(&stem.as_str())
        && !port("COM")
        && !port("LPT")
}

/// The characters `is_file_name` turns away, as people are told.
pub const NOT_IN_A_NAME: &str = sys::NOT_IN_A_NAME;

/// `text` without the separators it ends with, but for the one that is all of it.
pub fn without_end(text: &str) -> &str {
    let cut = text.trim_end_matches(is_separator);
    if cut.is_empty() { text } else { cut }
}

/// The ways programs write the start of a path in folder `folder` (whole), each with the separator at its
/// end: for finding such paths in a longer text. The first is Janus's own.
pub fn spellings(folder: &str) -> Vec<String> {
    let folder = without_end(folder);
    let own = if folder.ends_with(is_separator) { folder.to_owned() } else { format!("{folder}{MAIN_SEPARATOR}") };
    let others = sys::other_spellings(&own);
    std::iter::once(own).chain(others).collect()
}

/// `path` as a `file:` address. Only what would end the path there or be read as an escape is escaped:
/// agents show the address to their model as it is, which then reads the file by it.
pub fn file_url(path: &Path) -> String {
    let text = path.written();
    // A drive is no host: `file:///C:/…`.
    let top = if text.starts_with('/') || MAIN_SEPARATOR == '/' { "" } else { "/" };
    let text = text.replace(MAIN_SEPARATOR, "/").replace('%', "%25").replace('#', "%23").replace('?', "%3F");
    format!("file://{top}{text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::system::whole;

    #[test]
    fn a_path_is_said_as_people_write_it_there() {
        assert_eq!(said_on(sys::Os::Macos, Path::new("/Users/me"), ".config/opencode"), "~/.config/opencode");
        let there = said_on(sys::Os::Windows, Path::new(r"C:\Users\me"), ".codex");
        assert!(there.starts_with(r"C:\Users\me") && there.ends_with(".codex") && !there.contains('~'), "{there}");
    }

    #[test]
    fn a_path_is_under_a_folder_however_the_two_are_written() {
        let under = |p: &str, f: &str| is_under(Path::new(&whole(p)), Path::new(&whole(f)));
        assert!(under("/Users/me/.SSH/id", "/Users/me/.ssh") && under("/a/b", "/a/b"));
        assert!(under("/a/cafe\u{301}/x", "/a/caf\u{e9}"));
        assert!(!under("/a/.sshd/x", "/a/.ssh") && !under("/a", "/a/b"));
    }

    #[test]
    fn a_path_on_another_computer_is_known() {
        assert!(!is_elsewhere(Path::new(&whole("/a/b.md"))) && !is_elsewhere(Path::new("a/b.md")));
        #[cfg(windows)]
        for (path, elsewhere) in [
            (r"\\server\share\a.md", true),
            (r"\\?\UNC\server\share\a.md", true),
            (r"\\?\C:\a.md", false),
            (r"C:\a.md", false),
        ] {
            assert_eq!(is_elsewhere(Path::new(path)), elsewhere, "{path}");
        }
    }

    /// A name keeps `/` on every system, a whole path is the system's, and one goes back into the other.
    #[test]
    fn a_path_has_one_spelling() {
        let project = PathBuf::from(whole("/w/我的 项目"));
        assert_eq!(project.written(), whole("/w/我的 项目"));
        let file = project.at("src/子 目录/a.rs");
        assert_eq!(file.written(), whole("/w/我的 项目/src/子 目录/a.rs"));
        assert_eq!(project.join("src/子 目录").join("a.rs").written(), file.written());
        assert_eq!(file.name_from(&project).unwrap(), "src/子 目录/a.rs");
        assert_eq!(project.name_from(&project).unwrap(), "");
        assert_eq!(file.name_from(Path::new(&whole("/w/我的"))), None, "part of a name is no folder");
        assert_eq!(read("src/a.rs"), "src/a.rs");
        assert_eq!(read(&file.written()), file.written());
    }

    #[test]
    fn a_name_is_told_from_a_whole_path() {
        assert!(is_whole(&whole("/w/a")) && is_whole("~/a") && !is_whole("w/a"));
        assert!(stays_inside("a/./b") && !stays_inside("a/../../b") && !stays_inside(&whole("/w")));
        assert!(is_file_name("报告 1.md") && is_file_name(".env"));
        for no in ["", ".", "..", "a/b", "a\nb"] {
            assert!(!is_file_name(no), "{no:?}");
        }
    }

    #[test]
    fn a_folder_is_found_in_text_and_has_an_address() {
        assert_eq!(spellings(&whole("/w/"))[0], spellings(&whole("/w"))[0]);
        assert!(whole("/w/a.rs").starts_with(&spellings(&whole("/w"))[0]));
        let url = file_url(Path::new(&whole("/w/a b.rs")));
        assert!(url.starts_with("file:///") && url.ends_with("/w/a b.rs") && !url.contains('\\'), "{url}");
        assert!(file_url(Path::new(&whole("/w/预算 100%#1.md"))).ends_with("/w/预算 100%25%231.md"));
        assert_eq!((without_end("a/b/"), without_end("/")), ("a/b", "/"));
    }

    #[test]
    fn windows_own_names_are_not_taken() {
        for no in ["a:b", "a?", "NUL", "con.txt", "com1", "LPT9.log", "a.", "a ", "q\"t"] {
            assert!(!windows_takes(no), "{no}");
        }
        for ok in ["console", "com", "com10", "预算 (1).xlsx", ".env", "a.b"] {
            assert!(windows_takes(ok), "{ok}");
        }
    }
}
