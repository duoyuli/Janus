//! Finding a program by its name, as a terminal does.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The endings of what can be started, in the order a terminal tries them. Asked for `npx`, Windows itself
/// tries `.exe` alone, and npm puts `npx.cmd` there, with a shell script `npx` beside it.
const ENDINGS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

pub fn found(command: &str) -> PathBuf {
    find(command, &std::env::var_os("PATH").unwrap_or_default(), &ENDINGS).unwrap_or_else(|| command.into())
}

pub fn which(name: &str) -> Option<PathBuf> {
    find(name, &std::env::var_os("PATH").unwrap_or_default(), &[".exe"])
}

fn find(command: &str, path: &OsStr, endings: &[&str]) -> Option<PathBuf> {
    // Not followed: what the Store puts on `PATH` leads to no file that can be asked about.
    let is_file = |at: &Path| at.symlink_metadata().is_ok_and(|m| !m.is_dir());
    let at = |whole: PathBuf| {
        let named = endings.iter().any(|e| command.to_ascii_lowercase().ends_with(e)) && is_file(&whole);
        let ended = |e: &&str| {
            let mut name = whole.clone().into_os_string();
            name.push(e);
            Some(PathBuf::from(name)).filter(|p| is_file(p))
        };
        if named { Some(whole) } else { endings.iter().find_map(ended) }
    };
    if Path::new(command).is_absolute() {
        return at(command.into());
    }
    if command.contains(['/', '\\', ':']) {
        return None;
    }
    std::env::split_paths(path).filter(|dir| dir.is_absolute()).find_map(|dir| at(dir.join(command)))
}

#[cfg(test)]
mod tests {
    use super::{ENDINGS, find};

    #[test]
    fn a_program_is_found_by_its_name_as_a_terminal_finds_it() {
        let d = crate::testkit::scratch::dir("a_program_is_found_by_its_name");
        let (first, second) = (d.join("node js"), d.join("other"));
        for (dir, name) in
            [(&first, "npx"), (&first, "npx.cmd"), (&second, "npx.exe"), (&second, "uvx.exe"), (&first, "a.b.cmd")]
        {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::create_dir(first.join("uvx.cmd")).unwrap();
        let path = std::env::join_paths([&first, &second]).unwrap();
        let found = |command: &str| find(command, &path, &ENDINGS);
        // The shell script of that name is none that Windows starts; the first folder comes first.
        assert_eq!(found("npx"), Some(first.join("npx.cmd")));
        assert_eq!(found("npx.cmd"), Some(first.join("npx.cmd")));
        assert_eq!(found("npx.exe"), Some(second.join("npx.exe")));
        assert_eq!(found("uvx"), Some(second.join("uvx.exe")), "a folder is no program");
        assert_eq!(found("a.b"), Some(first.join("a.b.cmd")));
        assert_eq!(found(first.join("npx").to_str().unwrap()), Some(first.join("npx.cmd")), "a whole path too");
        assert!([found("nothing"), found("../npx"), find("a.b", &path, &[".exe"])].iter().all(Option::is_none));
    }
}
