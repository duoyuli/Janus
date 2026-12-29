//! The links written in Markdown and the files they lead to, read as the apps read them: what the
//! service lets a client open (`docs`, `files`) must be what a click there asks for.

use janus_base::paths::is_whole;
use std::path::is_separator;

/// The most of a line a destination is looked for in: longer than any path, and a line of brackets
/// alone is still read in one pass.
const LONGEST: usize = 4096;

/// A destination written in a text: where, without `<>` and the title, and what it says.
pub(crate) struct Link {
    pub at: std::ops::Range<usize>,
    pub target: String,
}

/// The inline links and pictures of `text`: `[a](target)`, `[a](<target>)`, `![a](target "title")`.
/// A target may hold spaces, as agents write the names of files, and brackets that close.
pub(crate) fn inline(text: &str) -> Vec<Link> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(i) = text[from..].find("](") {
        from += i + 2;
        let start = from + text[from..].len() - text[from..].trim_start_matches([' ', '\t']).len();
        if let Some(len) = destination(&text[start..]) {
            let start = start + usize::from(text[start..].starts_with('<'));
            let at = start..start + len;
            if !at.is_empty() {
                out.push(Link { target: unescaped(&text[at.clone()]), at });
            }
        }
    }
    out
}

/// How long the destination `s` begins with is, `<>` not counted; `None` when it does not end on its line.
fn destination(s: &str) -> Option<usize> {
    let pointed = s.starts_with('<');
    let s = if pointed { &s[1..] } else { s };
    let mut depth = 0;
    let mut escaped = false;
    let mut spaced = false;
    for (i, c) in s.char_indices().take_while(|(i, _)| *i < LONGEST) {
        match c {
            '\n' => return None,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '>' if pointed => return Some(i),
            _ if pointed => {}
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ')' => return Some(s[..i].trim_end().len()),
            // The title.
            '"' | '\'' if spaced => return Some(s[..i].trim_end().len()),
            _ => {}
        }
        spaced = c == ' ' || c == '\t';
    }
    None
}

/// `s` without the `\` Markdown takes before a mark that is meant as written.
fn unescaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => out.extend(chars.next()),
            _ => out.push(c),
        }
    }
    out
}

/// The targets of every link of a Markdown text: the inline ones, `[id]: target` and `<img src="target">`.
pub(crate) fn targets(text: &str) -> Vec<String> {
    let mut out: Vec<String> = inline(text).into_iter().map(|l| l.target).collect();
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with('[')
            && let Some((_, t)) = l.split_once("]:")
        {
            let t = t.trim_start();
            let t = match t.strip_prefix('<') {
                Some(t) => t.split('>').next(),
                None => t.split_whitespace().next(),
            };
            out.extend(t.map(str::to_string));
        }
    }
    let mut rest = text;
    while let Some(i) = rest.find("src=") {
        let after = &rest[i + 4..];
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'');
        let t = match q {
            Some(q) => after[1..].split(q).next().unwrap_or(""),
            None => after.split(|c: char| c == '>' || c.is_whitespace()).next().unwrap_or(""),
        };
        out.push(t.to_string());
        rest = after;
    }
    out.retain(|t| !t.is_empty());
    out
}

/// The path link `target` names, as written: `%20` and the like decoded, without the `#heading`, the
/// `?query` and the line agents put after a file (`a.md:12`). `None` for an address of anything else.
pub(crate) fn path_of(target: &str) -> Option<String> {
    let t = decode(target.split(['#', '?']).next().unwrap_or(""));
    let t = without_line(&t);
    let t = match t.get(..5) {
        // `file:///a/b`, and on Windows `file:///C:/a`. One with a computer's name in it is none of here.
        Some(scheme) if scheme.eq_ignore_ascii_case("file:") => {
            let path = t[5..].strip_prefix("//").filter(|p| p.starts_with('/'))?;
            path.strip_prefix('/').filter(|p| is_whole(p)).unwrap_or(path)
        }
        _ if has_scheme(t) => return None,
        _ => t,
    };
    // On Windows `\??\UNC\server` is one more way to say another computer.
    let device = t.trim_start_matches(is_separator).starts_with("??");
    (!t.is_empty() && !t.contains('\0') && !device).then(|| t.to_string())
}

/// `https:`, `mailto:`: more than the one letter of a drive before the first colon, and no folder.
fn has_scheme(t: &str) -> bool {
    t.split_once(':').is_some_and(|(s, _)| s.len() > 1 && !s.contains(is_separator))
}

/// `path` without the line, or line and column, after it.
fn without_line(path: &str) -> &str {
    let cut = |p: &'_ str| -> Option<usize> {
        let (before, n) = p.rsplit_once(':')?;
        (!before.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(before.len())
    };
    let once = cut(path).map_or(path, |at| &path[..at]);
    cut(once).map_or(once, |at| &once[..at])
}

/// `%20` and the like in a link, decoded.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn led(text: &str) -> Vec<String> {
        inline(text).iter().filter_map(|l| path_of(&l.target)).collect()
    }

    /// The ways agents write a link to a file whose name holds spaces, brackets or Chinese.
    #[test]
    fn a_link_names_its_whole_file() {
        for (text, file) in [
            ("[x](a b.md)", "a b.md"),
            ("[x](<a b.md>)", "a b.md"),
            ("[x](a%20b.md)", "a b.md"),
            ("[x]( <a b.md> \"说明\" )", "a b.md"),
            ("[x](a b.md \"it's (1)\")", "a b.md"),
            ("[x](周报/第 1 周 总结.md#结论)", "周报/第 1 周 总结.md"),
            ("[x](a b.md:12)", "a b.md"),
            ("[x](<a b.md:12:3>)", "a b.md"),
            ("[x](报告(终稿).md)", "报告(终稿).md"),
            ("[x](报告 (终稿).md)", "报告 (终稿).md"),
            (r"[x](a\_b \(1\).md)", "a_b (1).md"),
            ("[x](%E6%8A%A5%E5%91%8A%20%281%29.md)", "报告 (1).md"),
            ("[x](~/a b.md)", "~/a b.md"),
            ("![x](图 1.png)", "图 1.png"),
        ] {
            assert_eq!(led(text), [file], "{text}");
        }
        assert_eq!(led("见 [一](a b.md) 和 (顺便) [二](c d.md)。"), ["a b.md", "c d.md"]);
        assert_eq!(targets("[1]: <a b.md>\n[2]: c.md '标题'\n<img src=\"d e.png\">"), ["a b.md", "c.md", "d e.png"]);
    }

    /// An address is no file, and a bracket that never closes no link.
    #[test]
    fn an_address_is_no_file() {
        for text in [
            "[x](https://example.com/a b.md)",
            "[x](mailto:a@b.c)",
            "[x](file://server/a b.md)",
            "[x](a%00b.md)",
            "[x](/%3F%3F/UNC/server/a b.md)",
            "[x](#a b.md)",
            "[x]()",
            "[x](a b.md",
            "[x](a\nb.md)",
        ] {
            assert!(led(text).is_empty(), "{text}: {:?}", led(text));
        }
        assert_eq!(led("[x](file:///a%20b.md)").len(), 1);
        // A line of nothing but brackets is given up on.
        assert!(led(&"](".repeat(20_000)).is_empty());
    }
}
