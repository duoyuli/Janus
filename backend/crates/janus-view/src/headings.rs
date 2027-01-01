//! What an agent says it is thinking about: some write their thinking under headings of their own, a line
//! in bold over each part (`**Checking the sort order**`), which the line of a running turn repeats. Nothing
//! is made up for one that writes none.

/// The most characters a heading has; a longer line in bold is a sentence.
const MOST: usize = 80;

/// The newest heading in `thought`.
pub(super) fn newest(thought: &str) -> Option<String> {
    thought.lines().rev().find_map(|line| {
        let said = line.trim().strip_prefix("**")?.strip_suffix("**")?.trim();
        let one = !said.is_empty() && !said.contains("**") && said.chars().count() <= MOST;
        one.then(|| said.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_in_bold_is_a_heading() {
        let some = |t: &str| newest(t);
        assert_eq!(some("**先看分页**\n\n先看看。\n\n**核对排序**\n\n只按日期").as_deref(), Some("核对排序"));
        assert_eq!(some("  **Checking** \r\nso").as_deref(), Some("Checking"));
        for none in ["先看分页", "**还没写完", "看 **这里** 和 **那里**", "**这里** 和 **那里**", "****", "** **", ""]
        {
            assert_eq!(some(none), None, "{none}");
        }
        assert_eq!(some(&format!("**{}**", "长".repeat(81))), None);
    }
}
