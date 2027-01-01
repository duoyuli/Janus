//! A command as its agent typed it. Codex runs every one through the person's shell and reports that:
//! `/bin/zsh -lc 'cargo test'`; its own terminal shows `cargo test`.

use std::borrow::Cow;

/// `ran` without the shell it was handed to; as it is when it was handed to none, or how it is quoted is not plain.
pub(super) fn typed(ran: &str) -> Cow<'_, str> {
    unwrapped(ran).unwrap_or(Cow::Borrowed(ran))
}

fn unwrapped(ran: &str) -> Option<Cow<'_, str>> {
    let (shell, rest) = ran.split_once(' ')?;
    let (flag, script) = rest.split_once(' ')?;
    let shell = shell.rsplit('/').next()?;
    if !matches!(shell, "sh" | "bash" | "zsh") || !matches!(flag, "-c" | "-lc") {
        return None;
    }
    if let Some(inner) = script.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return (!inner.contains('\'')).then_some(Cow::Borrowed(inner));
    }
    if let Some(inner) = script.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return unescaped(inner).map(Cow::Owned);
    }
    let plain = |c: char| c.is_alphanumeric() || "_-./=:,@%+".contains(c);
    (!script.is_empty() && script.chars().all(plain)).then_some(Cow::Borrowed(script))
}

/// What is between double quotes as the shell reads it; none when it ends before the end.
fn unescaped(quoted: &str) -> Option<String> {
    let mut out = String::with_capacity(quoted.len());
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            '\\' => match chars.next()? {
                c @ ('"' | '\\' | '$' | '`') => out.push(c),
                c => out.extend(['\\', c]),
            },
            c => out.push(c),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn a_command_reads_as_it_was_typed() {
        assert_eq!(typed("/bin/zsh -lc 'cat a.py && cat b.md'"), "cat a.py && cat b.md");
        assert_eq!(typed(r#"bash -lc "echo \"it's\" \$HOME""#), r#"echo "it's" $HOME"#);
        assert_eq!(typed("/bin/zsh -lc ls"), "ls");
        assert_eq!(typed("/bin/zsh -lc 'printf \"a\nb\"'"), "printf \"a\nb\"", "over several lines");
        for other in [
            "cargo test",
            "zsh -lc",
            "zsh run.sh 'a'",
            "zsh -lc 'a' 'b'",
            r#"zsh -lc "a" "b""#,
            "zsh -lc 'a' && rm b",
            "python3 -c 'print(1)'",
            "",
        ] {
            assert_eq!(typed(other), other);
        }
    }
}
