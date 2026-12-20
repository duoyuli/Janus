//! The title the person gives a goal run or a chat (`rename`): what the lists and its page call it
//! from then on, in place of its goal or its first message. The goal itself stays as it was: the
//! lead never hears of a title. A Loop is called by its Loop and a consolidation by what it does.

use super::ops::{Reason, Why};
use super::{RecordKind, SoloKind};
use janus_base::lang::Lang;
use janus_base::tr;

/// The most characters a title the person gives may have: a line in the sidebar, not a message.
pub const TITLE_MAX: usize = 100;

/// Why a title the person gives is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleWhy {
    /// A Loop's session or a consolidation: their titles are not the person's to give.
    NotRenamed,
    Empty,
    TooLong,
}

impl Reason for TitleWhy {
    fn conflict(&self) -> bool {
        false
    }

    fn text(&self, lang: Lang) -> String {
        let l = lang;
        match self {
            TitleWhy::NotRenamed => l.pick("只有任务和对话可以改名", "Only a run or a chat can be renamed").into(),
            TitleWhy::Empty => l.pick("标题不能为空", "The title can't be empty").into(),
            TitleWhy::TooLong => {
                tr!(l, "标题不能超过 {TITLE_MAX} 个字", "The title can't be longer than {TITLE_MAX} characters")
            }
        }
    }
}

/// The title the person gives a record of `kind`, as it is kept: on one line, its blanks inside
/// made one space and those around it dropped; or why not.
// @project-doc docs/domains/20261031-run_lifecycle.md#record_title
pub fn given_title(kind: RecordKind, title: &str) -> Result<String, Why> {
    if !matches!(kind, RecordKind::Goal | RecordKind::Solo(SoloKind::Chat)) {
        return Err(TitleWhy::NotRenamed.into());
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(TitleWhy::Empty.into());
    }
    if title.chars().count() > TITLE_MAX {
        return Err(TitleWhy::TooLong.into());
    }
    Ok(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: RecordKind = RecordKind::Solo(SoloKind::Chat);

    fn why(kind: RecordKind, title: &str) -> String {
        given_title(kind, title).unwrap_err().text(Lang::Zh)
    }

    #[test]
    fn a_title_is_kept_on_one_line_without_the_blanks_around_it() {
        assert_eq!(given_title(CHAT, "  周报 \n 草稿\t二稿 ").unwrap(), "周报 草稿 二稿");
        assert_eq!(given_title(RecordKind::Goal, " 修登录 ").unwrap(), "修登录");
        assert_eq!(given_title(CHAT, &"字".repeat(TITLE_MAX)).unwrap().chars().count(), TITLE_MAX);
    }

    #[test]
    fn an_empty_or_too_long_title_is_refused_with_why() {
        assert_eq!(why(CHAT, " \n\t "), "标题不能为空");
        assert_eq!(why(RecordKind::Goal, &"字".repeat(TITLE_MAX + 1)), "标题不能超过 100 个字");
        assert_eq!(given_title(CHAT, "").unwrap_err().text(Lang::En), "The title can't be empty");
    }

    #[test]
    fn a_loop_or_a_consolidation_is_not_renamed() {
        for kind in [SoloKind::Loop, SoloKind::Consolidation] {
            assert_eq!(why(RecordKind::Solo(kind), "新名字"), "只有任务和对话可以改名");
        }
    }
}
