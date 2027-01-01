//! What a terminal would be showing of what a program wrote to it.

/// `written` without the sequences that color text and move the cursor, and with each line as it was last
/// drawn: a progress bar writes over its own line (`\r`) many times a second.
pub fn shown(written: &str) -> String {
    if !written.contains(['\u{1b}', '\r', '\u{8}']) {
        return written.to_string();
    }
    let plain = without_escapes(written);
    let lines = plain.split('\n').map(|line| {
        let line = line.trim_end_matches('\r');
        line.rsplit_once('\r').map_or(line, |(_, last)| last)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Escape sequences end as ECMA-48 has them: `ESC [` at a letter or one of `@[\]^_`{|}~`, `ESC ]` and the other
/// strings at BEL or `ESC \`. One that is not finished yet, at the end of output still coming, is left out too.
fn without_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{8}' => {}
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    chars.by_ref().find(|c| ('@'..='~').contains(c));
                }
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                // `ESC ( B` and its like choose a character set: one more character.
                Some(' '..='/') => {
                    chars.next();
                }
                _ => {}
            },
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn a_line_is_what_the_terminal_shows_last() {
        assert_eq!(shown("\u{1b}[32mPASSED\u{1b}[0m a\r\n\u{1b}[1;31mFAILED\u{1b}[0m b"), "PASSED a\nFAILED b");
        assert_eq!(shown("10%\r 50%\r100%\ndone\r\n"), "100%\ndone\n");
        assert_eq!(shown("\u{1b}]8;;https://a.example\u{7}a link\u{1b}]8;;\u{1b}\\ 🤔\u{1b}(B"), "a link 🤔");
        assert_eq!(shown("half\u{1b}[3"), "half", "one still coming");
        assert_eq!(shown("half\u{1b}"), "half");
        assert_eq!(shown("[32m is text"), "[32m is text");
    }
}
