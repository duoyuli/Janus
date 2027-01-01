//! What a command wrote, as its line in a conversation shows it: its last lines, the way a terminal ends.
//! A call still running and one that came back read the same.

use janus_base::lang::Lang;
use janus_base::tr;
use serde::Serialize;

/// The last lines shown.
const LINES: usize = 16;
/// The most characters of one of them.
const LINE_CHARS: usize = 400;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tail {
    /// The command that wrote it, as its agent typed it.
    pub command: String,
    pub text: String,
    /// What it leaves out, empty when that is nothing: there is more to open then.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cut: String,
}

/// The end of `output`, which `ran` wrote; none of one that says nothing. `more`: there was more before it than it
/// holds.
pub fn tail(ran: &str, output: &str, more: bool, l: Lang) -> Option<Tail> {
    let output = output.trim_end();
    if output.trim_start().is_empty() {
        return None;
    }
    let mut last: Vec<&str> = output.rsplit('\n').take(LINES + 1).collect();
    let earlier = last.len() > LINES;
    last.truncate(LINES);
    last.reverse();
    let long = last.iter().any(|x| x.chars().nth(LINE_CHARS).is_some());
    let cut = if earlier {
        tr!(l, "只显示最后 {LINES} 行", "Only the last {LINES} lines")
    } else if long || more {
        l.pick("太长，只显示一部分", "Too long to show in full").into()
    } else {
        String::new()
    };
    let lines: Vec<String> = last.into_iter().map(|x| line(x.trim_end())).collect();
    Some(Tail { command: super::command::typed(ran).into_owned(), text: lines.join("\n"), cut })
}

/// One line with its indentation, which says what belongs to what.
fn line(s: &str) -> String {
    match s.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_output_ends_as_its_terminal_does() {
        let long: String = (1..=5000).map(|i| format!("line {i}\n")).collect();
        let t = tail("", &long, false, Lang::Zh).unwrap();
        assert!(t.text.starts_with("line 4985\n") && t.text.ends_with("line 5000"), "{t:?}");
        assert_eq!(t.cut, "只显示最后 16 行");
        let whole = tail("/bin/zsh -lc 'cargo test'", "ok\r\n3 passed\n\n", false, Lang::Zh).unwrap();
        assert_eq!(
            (whole.command.as_str(), whole.text.as_str(), whole.cut.as_str()),
            ("cargo test", "ok\n3 passed", "")
        );
        assert_eq!(
            tail("", "ok", true, Lang::En).unwrap().cut,
            "Too long to show in full",
            "one line, and not its start"
        );
        assert_eq!(
            tail("", "def a():\n    return 1\n", false, Lang::Zh).unwrap().text,
            "def a():\n    return 1",
            "indented"
        );
        assert_eq!(tail("", " \n\n", false, Lang::Zh), None);
        let wide = tail("", &"x".repeat(16_000), false, Lang::Zh).unwrap();
        assert!(wide.text.chars().count() <= LINE_CHARS + 1 && !wide.cut.is_empty(), "one endless line is cut too");
    }
}
