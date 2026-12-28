//! How paths are written on Windows: `crate::paths` says which way Janus writes them.

/// `text`, a path as any program here writes one: a whole one with `\`, its drive in capitals and nothing
/// doubled; any other with `/`. `/c/a` is Git Bash's `C:\a`.
pub fn spelled(text: &str) -> String {
    let text = text
        .strip_prefix(r"\\?\UNC\")
        .map_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(text).to_string(), |share| format!(r"\\{share}"));
    let sep = |c: char| c == '/' || c == '\\';
    let mut chars = text.chars();
    let (a, b, c) = (chars.next(), chars.next(), chars.next());
    let drive = |c: Option<char>| c.filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase());
    let ends = |c: Option<char>| c.is_none_or(sep);
    let parts =
        |rest: &str, by: &str| rest.split(sep).filter(|p| !p.is_empty() && *p != ".").collect::<Vec<_>>().join(by);
    if let (Some(d), Some(':'), true) = (drive(a), b, c.is_some_and(sep)) {
        return format!(r"{d}:\{}", parts(&text[2..], r"\"));
    }
    if a == Some('/')
        && ends(c)
        && let Some(d) = drive(b)
    {
        return format!(r"{d}:\{}", parts(&text[2..], r"\"));
    }
    if a.is_some_and(sep) && b.is_some_and(sep) && c.is_some_and(|c| !sep(c)) {
        return format!(r"\\{}", parts(&text, r"\"));
    }
    text.replace('\\', "/")
}

/// The other ways `folder`, a whole path that ends in `\`, is written: with `/`, by Git Bash, and
/// escaped in JSON.
pub fn other_spellings(folder: &str) -> Vec<String> {
    let slashes = folder.replace('\\', "/");
    let bash =
        folder.get(..2).filter(|d| d.ends_with(':')).map(|d| format!("/{}{}", d[..1].to_lowercase(), &slashes[2..]));
    [Some(folder.replace('\\', r"\\")), Some(slashes), bash].into_iter().flatten().collect()
}

/// Whether Windows takes `name` for a file: some characters, some endings and the names of devices are its
/// own.
pub fn takes_name(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let port = |of: &str| stem.strip_prefix(of).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !name.ends_with(['.', ' '])
        && !DEVICES.contains(&stem.as_str())
        && !port("COM")
        && !port("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_programs_spelling_reads_as_one() {
        for text in [
            r"C:\Users\me\我的 项目\a.md",
            "C:/Users/me/我的 项目/a.md",
            r"c:\Users\me/我的 项目/./a.md",
            "/c/Users/me/我的 项目/a.md",
            r"\\?\C:\Users\me\我的 项目\a.md",
            r"C:\\Users\\me\\我的 项目\\a.md",
        ] {
            assert_eq!(spelled(text), r"C:\Users\me\我的 项目\a.md", "{text}");
        }
        for (text, one) in [
            (r"\\server\share\a", r"\\server\share\a"),
            ("//server/share/a", r"\\server\share\a"),
            (r"\\?\UNC\server\share\a", r"\\server\share\a"),
            ("c:/", r"C:\"),
            ("/c", r"C:\"),
            (r"C:\a\", r"C:\a"),
            (r"C:\a\..\b", r"C:\a\..\b"),
            (r"src\子 目录\a.rs", "src/子 目录/a.rs"),
            (r"~\a", "~/a"),
            ("/tmp/a", "/tmp/a"),
            ("", ""),
        ] {
            assert_eq!(spelled(text), one, "{text}");
        }
    }

    #[test]
    fn a_folder_is_known_by_every_spelling() {
        assert_eq!(other_spellings(r"C:\w\"), [r"C:\\w\\", "C:/w/", "/c/w/"]);
        assert_eq!(other_spellings(r"\\s\w\"), [r"\\\\s\\w\\", "//s/w/"]);
    }

    #[test]
    fn windows_own_names_are_not_taken() {
        for no in ["a:b", "a?", "NUL", "con.txt", "com1", "LPT9.log", "a.", "a ", "q\"t"] {
            assert!(!takes_name(no), "{no}");
        }
        for ok in ["console", "com", "com10", "预算 (1).xlsx", ".env", "a.b"] {
            assert!(takes_name(ok), "{ok}");
        }
    }
}
