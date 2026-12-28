//! What an Agent card's runtime line shows, worked out from the runtime as `GET /api/runtimes`
//! lists it: the state word after the version, the version menu (resume automatic updates, switch
//! back, install the current one again), Janus's own notes about the last install for the failure popover, and the hover text.
//! Clients only lay these out; whether the person already saw an automatic update is theirs.

use super::jobs::{JobAction, JobState};
use super::{RuntimeView, SourceView};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::problem::install::{Fault, not_on_windows, problem};
use janus_base::sys::Os;
use janus_base::tr;
use serde::Serialize;

/// How long "已自动更新" stays after the automatic job ended (ms).
const AUTO_UPDATED_FOR: i64 = 10 * 60 * 1000;

fn running(a: &RuntimeView) -> bool {
    a.job.as_ref().is_some_and(|j| j.state == JobState::Running)
}

fn failed(a: &RuntimeView) -> bool {
    a.job.as_ref().is_some_and(|j| j.state == JobState::Error)
}

fn has_current(a: &RuntimeView) -> bool {
    a.current.as_deref().is_some_and(|c| !c.is_empty())
}

/// The current version when it can be downloaded again. A release server offers only its newest,
/// and a fixed runtime is installed only as this Janus fixed it: an older one cannot be.
fn current_offered(a: &RuntimeView) -> Option<String> {
    let any = matches!(a.source, SourceView::Npm { .. }) && !a.fixed;
    let current = a.current.clone().filter(|c| !c.is_empty())?;
    (any || a.latest.as_ref().is_none_or(|l| *l == current)).then_some(current)
}

/// The installed versions other than the current one, the version installed last first.
fn others(a: &RuntimeView) -> Vec<String> {
    a.versions.iter().filter(|v| !v.current && !v.version.is_empty()).map(|v| v.version.clone()).collect()
}

janus_base::wire_enum! {
    /// The state after the version (`line.state`).
    pub(crate) enum CardState {
        Idle = "idle",
        Updating = "updating",
        Installing = "installing",
        /// An automatic update just finished.
        AutoUpdated = "autoUpdated",
        Failed = "failed",
        NotInstalled = "notInstalled",
        InstallFailed = "installFailed",
    }
}

/// Whether it is not here and cannot be: its maker's programs for `os` have no signature to check.
fn refused(a: &RuntimeView, os: Os) -> bool {
    !has_current(a) && !a.id.profile().runtime.runs_on(os)
}

/// Whether the job is, or was, the current version installed again: an install, not an update.
fn again(a: &RuntimeView) -> bool {
    a.job.as_ref().is_some_and(|j| j.action == JobAction::Reinstall)
}

fn state(a: &RuntimeView, now: i64) -> CardState {
    let updates = has_current(a) && !again(a);
    if running(a) {
        return if updates { CardState::Updating } else { CardState::Installing };
    }
    if failed(a) {
        return if updates { CardState::Failed } else { CardState::InstallFailed };
    }
    if !has_current(a) {
        return CardState::NotInstalled;
    }
    if auto_updated(a).is_some_and(|(_, until)| now < until) {
        return CardState::AutoUpdated;
    }
    CardState::Idle
}

/// When the automatic update that just finished ended, and when "已自动更新" stops showing.
fn auto_updated(a: &RuntimeView) -> Option<(i64, i64)> {
    let j = a.job.as_ref().filter(|j| j.state == JobState::Ok && j.action == JobAction::Auto)?;
    let ended = j.ended?;
    Some((ended, ended + AUTO_UPDATED_FOR))
}

/// Janus's own notes about the last install: the log's `== <time> <note>` lines without the time,
/// newest last. The tool's command line and output stay in the log (`GET /api/runtimes/{id}/log`);
/// a line naming the package or `node_modules` (an older log) is skipped too.
fn recent_notes(log: &str, limit: usize) -> Vec<String> {
    const HIDDEN: [&str; 3] = ["npm", "@agentclientprotocol/", "node_modules"];
    let notes: Vec<String> = log
        .lines()
        .filter_map(|line| {
            let s = line.trim().strip_prefix("== ")?;
            let (_, note) = s.split_once(' ')?;
            let note = note.trim();
            (!note.is_empty() && !HIDDEN.iter().any(|h| note.to_lowercase().contains(h))).then(|| note.to_string())
        })
        .collect();
    notes[notes.len().saturating_sub(limit)..].to_vec()
}

janus_base::wire_enum! {
    /// What a version menu entry does.
    pub(crate) enum MenuAction {
        Install = "install",
        Use = "use",
        Reinstall = "reinstall",
    }
}

/// One entry of the version menu.
#[derive(Serialize)]
pub(crate) struct MenuItem {
    action: MenuAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    label: String,
}

/// The automatic update a card shows "已自动更新" for, and until when.
#[derive(Serialize)]
pub(crate) struct AutoUpdated {
    key: String,
    until: i64,
}

/// The runtime line of one runtime (`line` on each runtime of `GET /api/runtimes?lang=`).
#[derive(Serialize)]
pub(crate) struct Line {
    state: CardState,
    word: Option<&'static str>,
    failure: Option<&'static str>,
    problem: Option<Problem>,
    running: bool,
    /// An action can be offered: install when nothing is, or the menu when it has something.
    install: bool,
    /// What trying again does after a failure; none where it would only fail again.
    retry: Option<MenuAction>,
    menu: Vec<MenuItem>,
    notes: Vec<String>,
    detail: String,
    hover: String,
    /// Which automatic update this is and until when its word shows: a client that already
    /// showed it once leaves it out.
    #[serde(rename = "autoUpdated")]
    auto_updated: Option<AutoUpdated>,
}

/// The runtime line of one runtime.
pub(crate) fn line(a: &RuntimeView, now: i64, lang: Lang) -> Line {
    line_on(Os::HERE, a, now, lang)
}

/// How runtime `a` stands, for the steward to say: its version, whether it is at work on one or
/// a newer one is there, and what went wrong with the last install.
pub struct Said {
    pub words: String,
    pub problem: Option<Problem>,
}

pub fn said(a: &RuntimeView, now: i64, l: Lang) -> Said {
    let line = line(a, now, l);
    let mut words: Vec<String> = a.current.iter().filter(|v| !v.is_empty()).cloned().collect();
    words.extend(line.failure.or(line.word).map(str::to_string));
    if let (true, false, Some(latest)) = (a.update_available, line.running, &a.latest) {
        words.push(tr!(l, "有新版本 {latest}", "{latest} is available"));
    }
    Said { words: words.join(" · "), problem: line.problem }
}

fn line_on(os: Os, a: &RuntimeView, now: i64, lang: Lang) -> Line {
    let refused = refused(a, os);
    let state = if refused { CardState::InstallFailed } else { state(a, now) };
    let word = match state {
        CardState::Updating => Some(lang.pick("更新中…", "Updating…")),
        CardState::Installing => Some(lang.pick("安装中…", "Installing…")),
        CardState::AutoUpdated => Some(lang.pick("已自动更新", "Auto-Updated")),
        CardState::NotInstalled => Some(lang.pick("运行组件还没装", "Runtime Not Installed")),
        _ => None,
    };
    let failure = match state {
        CardState::Failed => Some(lang.pick("更新没成功", "Update Didn't Finish")),
        CardState::InstallFailed if refused => Some(lang.pick("装不了", "Can't Be Installed")),
        CardState::InstallFailed => Some(lang.pick("安装没成功", "Installation Didn't Finish")),
        _ => None,
    };
    let mut menu = vec![];
    if a.pinned {
        let label = match a.latest.as_deref().filter(|l| !l.is_empty()) {
            None => lang.pick("恢复自动更新", "Resume Auto-Updates").to_string(),
            Some(latest) => tr!(lang, "恢复自动更新（{latest}）", "Resume Auto-Updates ({latest})"),
        };
        menu.push(MenuItem { action: MenuAction::Install, version: None, label });
    }
    // A fixed runtime (Pi) runs the versions this Janus tested: there is nothing to switch to.
    for v in others(a).into_iter().filter(|_| !a.fixed) {
        let label = tr!(lang, "切回 {v}", "Switch to {v}");
        menu.push(MenuItem { action: MenuAction::Use, version: Some(v), label });
    }
    if let Some(v) = current_offered(a) {
        let label = tr!(lang, "重新安装 {v}", "Reinstall {v}");
        menu.push(MenuItem { action: MenuAction::Reinstall, version: Some(v), label });
    }
    let hover = if !has_current(a) {
        lang.pick(
            "第一次检查 Agent 时会自动装。装不上时可以在这里再来一次。",
            "It installs the first time you check the Agent. If that doesn't work, try again here.",
        )
    } else if a.fixed {
        lang.pick(
            "Janus 用它启动 Agent。版本由 Janus 锁定，随 Janus 升级；正在跑的会话不受影响。",
            "Janus uses it to start Agents. Janus fixes its version and updates it with Janus; sessions already running keep their version.",
        )
    } else if a.pinned {
        lang.pick(
            "你选了这个版本，它不会被自动更新，直到你恢复自动更新。",
            "You picked this version, so it won't auto-update until you resume auto-updates.",
        )
    } else {
        lang.pick(
            "Janus 用它启动 Agent。它会自动保持最新，正在跑的会话不受影响。",
            "Janus uses it to start Agents. It keeps itself up to date; sessions already running keep their version.",
        )
    };
    let raw = a.job.as_ref().map(|j| j.detail.as_str()).unwrap_or_default();
    // What went wrong and what to do, from what the failure came down to when it happened.
    let fault = if refused { Some(Fault::NotOnWindows) } else { a.job.as_ref().and_then(|j| j.fault) };
    let problem = failure.zip(fault).map(|(title, fault)| {
        problem(fault, raw, &a.log, a.name, title, lang)
            .logs(janus_base::problem::Logs::Runtime { id: a.id.as_str().to_string() })
    });
    Line {
        state,
        word,
        failure,
        problem,
        running: running(a),
        install: !refused && !has_current(a) && !running(a) && menu.is_empty(),
        retry: failure.filter(|_| !refused).map(|_| if again(a) { MenuAction::Reinstall } else { MenuAction::Install }),
        menu,
        notes: recent_notes(&a.log, 4),
        detail: if raw.is_empty() {
            lang.pick("没有更多信息", "Nothing more to show").to_string()
        } else {
            raw.to_string()
        },
        hover: if refused { not_on_windows(a.name, lang) } else { hover.to_string() },
        auto_updated: auto_updated(a).map(|(ended, until)| AutoUpdated { key: format!("{}@{ended}", a.id), until }),
    }
}

/// One runtime as `GET /api/runtimes?lang=` returns it: the runtime and its line.
#[derive(Serialize)]
pub struct Dressed {
    #[serde(flatten)]
    runtime: RuntimeView,
    line: Line,
}

/// The runtimes as `GET /api/runtimes` returns them, each with its `line` in `lang`.
pub fn dress(runtimes: Vec<RuntimeView>, now: i64, lang: Lang) -> Vec<Dressed> {
    runtimes.into_iter().map(|runtime| Dressed { line: line(&runtime, now, lang), runtime }).collect()
}

#[cfg(test)]
mod tests {
    use super::super::VersionView;
    use super::super::jobs::JobView;
    use super::*;
    use crate::kinds::AgentKind;
    use janus_base::lang::Lang::{En, Zh};

    fn job(state: JobState, action: JobAction, ended: Option<i64>) -> Option<JobView> {
        let fault = (state == JobState::Error).then_some(Fault::Unknown);
        Some(JobView { state, action, detail: String::new(), started: 0, ended, fault })
    }

    fn missing(job: Option<JobView>) -> RuntimeView {
        RuntimeView {
            id: AgentKind::Codex,
            name: "Codex",
            package: None,
            source: SourceView::Npm { package: None },
            current: None,
            versions: vec![],
            pinned: false,
            fixed: false,
            latest: None,
            checked_at: None,
            update_available: false,
            job,
            log: String::new(),
        }
    }

    fn runtime(job: Option<JobView>) -> RuntimeView {
        let version = |v: &str, at: i64, current: bool| VersionView {
            version: v.into(),
            installed_at: Some(at),
            reference: serde_json::Value::Null,
            current,
        };
        RuntimeView {
            current: Some("1.2.0".into()),
            latest: Some("1.3.0".into()),
            versions: vec![version("1.2.0", 3, true), version("1.1.0", 2, false), version("1.0.0", 1, false)],
            ..missing(job)
        }
    }

    #[test]
    fn a_runtime_line_says_how_its_version_stands() {
        use JobAction::{Auto, Install};
        use JobState::{Error, Ok, Running};
        let now = 1_000_000;
        assert_eq!(state(&runtime(job(Running, Install, None)), now), CardState::Updating);
        assert_eq!(state(&missing(job(Running, Install, None)), now), CardState::Installing);
        assert_eq!(state(&missing(job(Error, Install, Some(1))), now), CardState::InstallFailed);
        assert_eq!(state(&missing(None), now), CardState::NotInstalled);
        assert_eq!(state(&runtime(job(Error, Auto, Some(1))), now), CardState::Failed);
        let auto = runtime(job(Ok, Auto, Some(now - 1000)));
        assert_eq!(state(&auto, now), CardState::AutoUpdated);
        assert_eq!(state(&auto, now + AUTO_UPDATED_FOR), CardState::Idle, "the word goes after a while");
        let l = serde_json::to_value(line(&auto, now, En)).unwrap();
        assert_eq!(l["word"], "Auto-Updated");
        assert_eq!(l["autoUpdated"]["key"], format!("codex@{}", now - 1000));
        assert_eq!(state(&runtime(job(Ok, Install, Some(now))), now), CardState::Idle);
    }

    #[test]
    fn the_version_menu_resumes_updates_switches_back_and_reinstalls() {
        let mut a = runtime(job(JobState::Ok, JobAction::Install, Some(0)));
        a.pinned = true;
        let l = serde_json::to_value(line(&a, 0, Zh)).unwrap();
        let labels: Vec<&str> = l["menu"].as_array().unwrap().iter().map(|m| m["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["恢复自动更新（1.3.0）", "切回 1.1.0", "切回 1.0.0", "重新安装 1.2.0"]);
        assert_eq!(
            (l["menu"][0]["action"].as_str(), l["menu"][1]["version"].as_str()),
            (Some("install"), Some("1.1.0"))
        );
        assert_eq!(l["hover"], "你选了这个版本，它不会被自动更新，直到你恢复自动更新。");
        let mut failed = job(JobState::Error, JobAction::Install, Some(1));
        failed.as_mut().unwrap().detail = "网络不通".into();
        let l = serde_json::to_value(line(&missing(failed), 0, En)).unwrap();
        assert_eq!((l["install"].as_bool(), l["failure"].as_str()), (Some(true), Some("Installation Didn't Finish")));
        assert!(l["menu"].as_array().unwrap().is_empty(), "nothing to install again");
        assert_eq!(l["retry"], "install");
        assert_eq!(l["detail"], "网络不通");
        assert!(l["problem"]["title"].is_string(), "a failure says what to do");
    }

    /// The problem a failure shows comes from what it came down to when it failed, not from
    /// reading its words again.
    #[test]
    fn a_failure_s_problem_follows_its_fault() {
        let mut failed = job(JobState::Error, JobAction::Install, Some(1));
        failed.as_mut().unwrap().fault = Some(Fault::NodeTooOld);
        failed.as_mut().unwrap().detail = "安装命令失败".into();
        let p = line(&missing(failed), 0, Zh).problem.unwrap();
        assert_eq!(p.title, "Node 版本太旧了");
    }

    /// What cannot be installed here says so before anyone tries, and offers no try.
    #[test]
    fn a_runtime_that_cannot_be_installed_offers_no_install() {
        let mut grok = missing(None);
        (grok.id, grok.name) = (AgentKind::Grok, "Grok");
        let l = line_on(Os::Windows, &grok, 0, Zh);
        assert_eq!((l.state, l.failure, l.install, l.retry), (CardState::InstallFailed, Some("装不了"), false, None));
        assert!(l.problem.unwrap().title.contains("Grok 在 Windows 上装不了"));
        assert!(l.hover.starts_with("Grok 在 Windows 上装不了"), "{}", l.hover);
        let l = line_on(Os::Macos, &grok, 0, Zh);
        assert_eq!((l.state, l.install), (CardState::NotInstalled, true));
        assert!(line_on(Os::Windows, &missing(None), 0, Zh).install, "Codex is signed");
    }

    /// The current version installed again reads as an install, never as an update.
    #[test]
    fn a_reinstall_says_it_installs() {
        let l = line(&runtime(job(JobState::Running, JobAction::Reinstall, None)), 0, Zh);
        assert_eq!((l.state, l.word), (CardState::Installing, Some("安装中…")));
        let l = line(&runtime(job(JobState::Error, JobAction::Reinstall, Some(1))), 0, Zh);
        assert_eq!(
            (l.state, l.failure, l.retry),
            (CardState::InstallFailed, Some("安装没成功"), Some(MenuAction::Reinstall))
        );
        assert!(!l.install, "it is installed");
        assert_eq!(line(&runtime(job(JobState::Ok, JobAction::Reinstall, Some(1))), 1, Zh).state, CardState::Idle);
    }

    /// Pi's runtime runs the versions Janus fixed: no older one to switch back to, and the hover
    /// says why. What can no longer be downloaded is not offered: another version than the one
    /// fixed, or than a release server's newest.
    #[test]
    fn only_what_can_be_downloaded_is_reinstalled() {
        let mut a = runtime(job(JobState::Ok, JobAction::Install, Some(0)));
        a.fixed = true;
        assert!(line(&a, 0, Zh).menu.is_empty(), "older than this Janus's");
        a.latest = a.current.clone();
        let l = line(&a, 0, Zh);
        assert_eq!(l.menu.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(), ["重新安装 1.2.0"]);
        assert!(l.hover.contains("版本由 Janus 锁定"), "{}", l.hover);

        let mut a = runtime(None);
        a.source = SourceView::Release { manifest: None };
        let reinstalls = |a: &RuntimeView| line(a, 0, Zh).menu.iter().any(|m| m.action == MenuAction::Reinstall);
        assert!(!reinstalls(&a), "its server offers 1.3.0 only");
        a.latest = None;
        assert!(reinstalls(&a), "not known to be older");
    }

    #[test]
    fn the_failure_notes_are_janus_own() {
        let log = "== 10:00 开始安装 1.3.0\n$ npm install @agentclientprotocol/codex-acp\nadded 3 packages\n== 10:01 npm 退出码 1\n== 10:02 安装失败\n== 10:03 \n";
        assert_eq!(recent_notes(log, 4), ["开始安装 1.3.0", "安装失败"]);
        assert_eq!(recent_notes(log, 1), ["安装失败"]);
    }
}
