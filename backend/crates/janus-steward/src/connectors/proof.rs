//! Whether what the collecting agent says it read is in what a tool answered: a key as a whole
//! value or a whole id, a link as a whole address. An answer is JSON (looked in value by value),
//! or text: a mail, a page, JSON cut off at its end or written inside a string, whose escapes
//! (`\/`, `\u0026`) are read as well.

use serde_json::Value;
use std::borrow::Cow;

/// How much of the original an item keeps.
const TEXT: usize = 1500;

/// What the agent gave to be found in the tools' answers.
#[derive(Clone, Copy)]
pub(super) enum Needle<'a> {
    Key(&'a str),
    Link(&'a str),
}

impl<'a> Needle<'a> {
    /// `key` as given: an address is looked for as one.
    pub(super) fn key(key: &'a str) -> Needle<'a> {
        if key.starts_with("https://") || key.starts_with("http://") { Needle::Link(key) } else { Needle::Key(key) }
    }

    fn text(self) -> &'a str {
        match self {
            Needle::Key(s) | Needle::Link(s) => s,
        }
    }

    /// Where `text` holds it whole.
    fn find(self, text: &str) -> Option<usize> {
        let needle = self.text();
        if needle.is_empty() {
            return None;
        }
        text.match_indices(needle).map(|(at, _)| at).find(|&at| {
            let (before, after) = (&text[..at], &text[at + needle.len()..]);
            match self {
                Needle::Link(_) => !before.ends_with(|c: char| c.is_ascii_alphanumeric()) && address_ends(after),
                Needle::Key(_) => {
                    is_value(before, after)
                        || is_id(needle)
                            && !goes_on(before.chars().rev(), &['.', '@', '+'])
                            && !goes_on(after.chars(), &['.', '@', '+'])
                }
            }
        })
    }

    /// Whether a value of `v` holds it.
    fn is_in(self, v: &Value) -> bool {
        match v {
            Value::String(s) => readings(s).iter().any(|t| self.find(t).is_some()),
            Value::Number(n) => matches!(self, Needle::Key(k) if n.to_string() == k),
            Value::Array(a) => a.iter().any(|x| self.is_in(x)),
            Value::Object(o) => o.values().any(|x| self.is_in(x)),
            _ => false,
        }
    }

    /// Whether `answer` holds it.
    pub(super) fn is_in_answer(self, answer: &str) -> bool {
        match serde_json::from_str::<Value>(answer) {
            Ok(v) => self.is_in(&v),
            Err(_) => readings(answer).iter().any(|t| self.find(t).is_some()),
        }
    }

    /// What of `answer` is about it: the entry of a list it is in when the answer is JSON, else
    /// the text from a little before it. None when the answer does not hold it.
    pub(super) fn excerpt(self, answer: &str) -> Option<String> {
        if let Ok(v) = serde_json::from_str::<Value>(answer) {
            let entry = self.is_in(&v).then(|| self.entry(&v, &v))?;
            let text = serde_json::to_string_pretty(entry).unwrap_or_default();
            return Some(janus_base::text::clip(&text, TEXT));
        }
        readings(answer).iter().find_map(|t| {
            let at = self.find(t)?;
            let start = t[..at].char_indices().rev().nth(300).map_or(0, |(i, _)| i);
            Some(janus_base::text::clip(&t[start..], TEXT))
        })
    }

    /// The innermost entry of a list in `v` that holds it, else `best`.
    fn entry<'v>(self, v: &'v Value, best: &'v Value) -> &'v Value {
        match v {
            Value::Array(a) => a.iter().find(|x| self.is_in(x)).map_or(best, |x| self.entry(x, x)),
            Value::Object(o) => o.values().find(|x| self.is_in(x)).map_or(best, |x| self.entry(x, best)),
            _ => best,
        }
    }
}

/// Whether `link` can be kept as an address the person opens: https, written out whole, with
/// nothing no address holds.
pub(super) fn is_address(link: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || c.is_control() || "\"<>\\`…".contains(c);
    link.strip_prefix("https://").is_some_and(|rest| !rest.is_empty()) && !link.contains(odd) && !link.ends_with("...")
}

/// Whether an address ends where `after` begins: what follows is no part of one, but a mark that
/// closes a sentence or a bracket. One cut off (`…`) does not end there.
fn address_ends(after: &str) -> bool {
    let mut rest = after.trim_start_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '*', '\'', '|']);
    if after.starts_with("...") {
        return false;
    }
    // `<address|its text>`, a table's cell, a list of addresses: no space comes between.
    let next_address = rest.starts_with("https://") || rest.starts_with("http://");
    if after.starts_with('|') || after.starts_with([',', ';']) && next_address {
        return true;
    }
    if let Some(escaped) = rest.strip_prefix('\\') {
        // Inside JSON's string: a line's end or a quote, nothing else.
        return escaped.starts_with(['n', 'r', 't', '"']);
    }
    let marks = after.len() > rest.len();
    let Some(next) = rest.chars().next() else { return true };
    rest = &rest[next.len_utf8()..];
    match next {
        '…' => false,
        _ if next.is_whitespace() || next.is_control() => true,
        '"' | '<' | '>' | '`' => true,
        // `)以后`: the text goes on after the bracket. Without one, letters are the address's.
        _ if next.is_alphanumeric() => !next.is_ascii() && marks,
        _ => !next.is_ascii() || rest.is_empty() && next == '_',
    }
}

/// Whether the word at the edge `next` starts from goes on past it: with a letter, a digit, `_`
/// or `-`, or by one of `joints` with one of those behind it.
fn goes_on(next: impl Iterator<Item = char>, joints: &[char]) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut next = next;
    match next.next() {
        Some(c) if joints.contains(&c) => next.next().is_some_and(word),
        Some(c) => word(c),
        None => false,
    }
}

/// Whether `key` reads as an id, not as a word a text has anyway: in one piece, with a digit or a
/// mark that joins an id's or a path's parts.
fn is_id(key: &str) -> bool {
    !key.contains(char::is_whitespace) && key.contains(|c: char| c.is_ascii_digit() || "/_.@#".contains(c))
}

/// Whether what stands between `before` and `after` is a value by itself: a whole line, what a
/// line's label (`id: …`) names, or a string of JSON cut off at its end, not a field's name.
fn is_value(before: &str, after: &str) -> bool {
    let (before, after) = (before.trim_end_matches([' ', '\t']), after.trim_start_matches([' ', '\t']));
    let quoted = before.ends_with('"') && after.starts_with('"') && !after[1..].trim_start().starts_with(':');
    let begins = before.is_empty() || before.ends_with(['\n', ':', '：']);
    let ends = after.is_empty() || after.starts_with(['\n', '\r']);
    quoted || begins && ends
}

/// `text` as it is, and with JSON's escapes read, once and twice over (JSON in a string of JSON).
fn readings(text: &str) -> Vec<Cow<'_, str>> {
    let mut all = vec![Cow::Borrowed(text)];
    for _ in 0..2 {
        let last = &all[all.len() - 1];
        if !last.contains('\\') {
            break;
        }
        let read = unescaped(last);
        all.push(Cow::Owned(read));
    }
    all
}

/// `text` with JSON's escapes read; what is no escape stays.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(c) = rest.chars().next() else {
            out.push('\\');
            break;
        };
        // A character past `\uFFFF` is two of them: as long an escape as can stand for one.
        let coded = [12, 6].iter().find_map(|n| {
            let code = rest.get(..n - 1).filter(|_| c == 'u')?;
            serde_json::from_str::<String>(&format!("\"\\{code}\""))
                .ok()
                .filter(|s| s.chars().count() == 1)
                .map(|s| (s, n - 1))
        });
        if let Some((s, n)) = coded {
            out.push_str(&s);
            rest = &rest[n..];
            continue;
        }
        match c {
            '/' | '"' | '\\' => out.push(c),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            _ => {
                out.push('\\');
                out.push(c);
            }
        }
        rest = &rest[c.len_utf8()..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_keeps_the_entry_its_key_is_in() {
        let answer = r#"[{"id":"9001","subject":{"title":"Fix race","url":"x"},"reason":"mention"},{"id":"9002","subject":{"title":"Bump serde"}}]"#;
        let text = Needle::key("9001").excerpt(answer).unwrap();
        assert!(text.contains("Fix race") && text.contains("mention"), "{text}");
        assert!(!text.contains("Bump serde"));
        // Plain text: from a little before the key.
        let text = Needle::key("key-123456").excerpt("前面的话。标题：周报 key-123456 正文").unwrap();
        assert!(text.starts_with("前面的话"));
        assert!(Needle::key("9003").excerpt(answer).is_none());
    }

    #[test]
    fn escapes_are_read_as_json_writes_them() {
        assert_eq!(unescaped(r#"a\/b\"c\\d\u0026e\ud83d\ude00f\nq"#), "a/b\"c\\d&e😀f\nq");
        // Cut off in one, or not one at all: as it is.
        assert_eq!(unescaped(r"a\u00"), r"a\u00");
        assert_eq!(unescaped(r"C:\Dir\"), r"C:\Dir\");
    }

    #[test]
    fn an_address_ends_where_its_text_goes_on() {
        for after in [
            "",
            " x",
            "。",
            "，见",
            ")",
            ").",
            ")以后",
            "**",
            "\"",
            "\\n",
            "\n",
            ">",
            "》",
            "|标题>",
            "|Release thread>",
            "|done|",
            ",https://x.example/b",
            ";http://x",
        ] {
            assert!(address_ends(after), "{after}");
        }
        for after in
            ["/x", "1", "?a=1", ".html", ",2", ",x", ";a=1", "以后", "…", "...", "%20", "\\u0026b", "-x", "#a", "&b=1"]
        {
            assert!(!address_ends(after), "{after}");
        }
    }
}
