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

/// `program`, whose short names are `short`, with `args` as one line that PowerShell, cmd and Git Bash all run. No quoting
/// means the same to the three, so the path goes without any: with `/`, which Git Bash does not take for an escape, and by
/// its short names when it has a space. What is left (a drive without short names, a `'` or `&` in a name) starts PowerShell,
/// which each of them can.
pub fn command_line(program: &str, short: Option<&str>, args: &str) -> String {
    let bare = |path: &str| {
        let path = path.replace('\\', "/");
        path.chars().all(|c| c.is_alphanumeric() || ":/._-~".contains(c)).then_some(path)
    };
    match bare(program).or_else(|| short.and_then(bare)) {
        Some(path) => format!("{path} {args}"),
        None => {
            let path = program.replace('\\', "/").replace('\'', "''");
            format!("powershell -NoProfile -Command \"& '{path}' {args}\"")
        }
    }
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
    fn a_command_is_written_for_every_shell() {
        let line = |program, short| command_line(program, short, "guide");
        assert_eq!(line(r"C:\Users\李小明\Janus\janus.exe", None), "C:/Users/李小明/Janus/janus.exe guide");
        let short = Some(r"C:\Users\4C5B~1\Janus\janus.exe");
        assert_eq!(line(r"C:\Users\李 小明\Janus\janus.exe", short), "C:/Users/4C5B~1/Janus/janus.exe guide");
        for (program, short, path) in [
            (r"D:\my apps\janus.exe", None, "D:/my apps/janus.exe"),
            (r"D:\my apps\janus.exe", Some(r"D:\my apps\janus.exe"), "D:/my apps/janus.exe"),
            (r"C:\O'Neil\janus.exe", Some(r"C:\O'Neil\janus.exe"), "C:/O''Neil/janus.exe"),
            (r"C:\a&b (x)\janus.exe", Some(r"C:\A&B(X)~1\janus.exe"), "C:/a&b (x)/janus.exe"),
        ] {
            assert_eq!(line(program, short), format!("powershell -NoProfile -Command \"& '{path}' guide\""));
        }
    }
}
