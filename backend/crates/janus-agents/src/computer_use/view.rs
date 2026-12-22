//! What an Agent's 「操作电脑」 line says: whether its sessions can operate this Mac, what is still
//! missing, and what was asked of it. Clients only lay it out.

use super::{LOG, Standing};
use janus_base::lang::Lang;
use janus_base::problem::{Logs, Problem};
use serde::Serialize;

janus_base::wire_enum! {
    /// Where it stands (`computerUse.state`).
    pub enum LineState {
        /// Sessions have the tools.
        Ready = "ready",
        /// Being downloaded, or about to be.
        Preparing = "preparing",
        /// It could not be got: `problem` says why, and it can be tried again.
        Failed = "failed",
        /// macOS has not let it look at the screen or operate apps.
        NotPermitted = "notPermitted",
        /// The last session could not start it, and went on without.
        NotStarted = "notStarted",
    }
}

/// The line, on each Agent that has one (`computerUse` in `GET /api/setup`).
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub state: LineState,
    pub text: &'static str,
    /// What to know or do about it, under the text.
    pub note: &'static str,
    /// Why it does not work, when there is more to say than the note.
    pub problem: Option<Problem>,
    /// Asking for it again does something (`POST /api/computer-use/prepare`).
    pub retry: bool,
}

/// Agent's line in `l`.
// @project-doc docs/architecture/20261031-runtimes.md#computer_use
pub fn line(s: &Standing, l: Lang) -> Line {
    let later = l.pick(
        "Janus 在后台从 OpenAI 下载这个程序，约 33 MB。现在开的会话还不能操作电脑，之后的可以。",
        "Janus is downloading OpenAI's program for this in the background, about 33 MB. Sessions opened now can't operate the Mac yet; later ones can.",
    );
    let without =
        l.pick("会话照常进行，只是不能操作电脑。", "Sessions work as usual; they just can't operate the Mac.");
    if !s.ready {
        return match &s.failure {
            Some(f) if !s.preparing => {
                let title = l.pick("操作电脑的程序没准备好", "The program for operating the Mac isn't ready");
                let what = l.pick("操作电脑的程序", "the program for operating the Mac");
                let problem = janus_base::problem::install::problem(f.fault, &f.detail, "", what, title, l);
                Line {
                    state: LineState::Failed,
                    text: l.pick("没准备好", "Not Ready"),
                    note: without,
                    problem: Some(problem.logs(Logs::Runtime { id: LOG.into() })),
                    retry: true,
                }
            }
            _ => Line {
                state: LineState::Preparing,
                text: l.pick("正在准备…", "Getting Ready…"),
                note: later,
                problem: None,
                retry: false,
            },
        };
    }
    if let Some(why) = &s.not_started {
        let title = l.pick(
            "上次会话没能启动操作电脑的程序",
            "The last session couldn't start the program for operating the Mac",
        );
        return Line {
            state: LineState::NotStarted,
            text: l.pick("上次没启动起来", "Didn't Start Last Time"),
            note: l.pick(
                "那次会话照常进行，只是不能操作电脑。下次会话会再试。",
                "That session went on without it. The next one tries again.",
            ),
            problem: Some(Problem::unknown(title, why, l)),
            retry: false,
        };
    }
    if s.not_permitted {
        return Line {
            state: LineState::NotPermitted,
            text: l.pick("缺 macOS 权限", "Needs macOS Permission"),
            note: l.pick(
                "到「系统设置 › 隐私与安全性」，在「屏幕录制」和「辅助功能」里都打开「Codex Computer Use」，再让它试一次。",
                "In System Settings › Privacy & Security, turn on Codex Computer Use under both Screen Recording and Accessibility, then have it try again.",
            ),
            problem: None,
            retry: false,
        };
    }
    Line {
        state: LineState::Ready,
        text: l.pick("能看和操作这台 Mac 上的应用", "Can See and Operate Apps on This Mac"),
        note: l.pick(
            "权限是「完全访问」时，它操作应用前不会逐个问你；换成会先问的权限，就在 Janus 里问。第一次用时，macOS 会请你给「Codex Computer Use」打开「屏幕录制」和「辅助功能」。",
            "With full access it doesn't ask before operating each app; with a permission mode that asks, it asks in Janus. The first time, macOS has you turn on Screen Recording and Accessibility for Codex Computer Use.",
        ),
        problem: None,
        retry: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtimes::jobs::Failure;
    use janus_base::problem::install::Fault;

    /// What a person reads first is what they can do something about; a copy that works says how
    /// it asks, and what failed earlier no longer shows.
    #[test]
    fn the_line_says_what_is_missing_first() {
        let state = |s: &Standing| line(s, Lang::Zh).state;
        let failure = Some(Failure { detail: "没能连上下载服务器".into(), fault: Fault::Network });
        assert_eq!(state(&Standing { preparing: true, ..Default::default() }), LineState::Preparing);
        let failed = Standing { failure: failure.clone(), ..Default::default() };
        let l = line(&failed, Lang::Zh);
        assert_eq!(l.state, LineState::Failed);
        assert!(l.problem.unwrap().title.contains("连不上"), "the reason, and what to do");
        assert_eq!(state(&Standing { preparing: true, ..failed }), LineState::Preparing, "being tried again");

        let ready = Standing { ready: true, failure, ..Default::default() };
        let l = line(&ready, Lang::Zh);
        assert!(l.state == LineState::Ready && l.problem.is_none(), "an update that failed takes nothing away");
        assert!(l.note.contains("完全访问") && l.note.contains("不会逐个问你"), "{}", l.note);
        let refused = Standing { not_permitted: true, ..ready.clone() };
        let l = line(&refused, Lang::Zh);
        assert!(l.state == LineState::NotPermitted && l.note.contains("屏幕录制") && l.note.contains("辅助功能"));
        let broken = Standing { not_started: Some("exited".into()), ..refused };
        let l = line(&broken, Lang::En);
        assert_eq!((l.state, l.problem.unwrap().detail.as_str()), (LineState::NotStarted, "exited"));
    }
}
