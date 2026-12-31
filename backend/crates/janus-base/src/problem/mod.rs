//! What went wrong, said so the person knows what to do next: one line on what happened, one on
//! what they can do, the buttons that take them there, and the tool's own words kept for the
//! details. Every error the person sees is one: a refused request (`http::ApiError`), a failure a
//! view shows (a run, an account, a sync), a check that did not pass. The words are written here,
//! on the server, in the person's language; the clients only lay them out.
//!
//! An error from elsewhere (a model gateway, an agent, git, npm, a mail server) is read by the
//! module for its source, which knows that source's errors and what fixes them; one none of them
//! knows is `Problem::unknown`, its words in the details and a way to report it.

use crate::lang::Lang;
use crate::tr;
use serde::{Deserialize, Serialize};

pub mod account;
pub mod agent;
pub mod git;
pub mod install;
pub mod net;

crate::wire_enum! {
    /// Who can make it right, which decides how it is said.
    pub enum Owner {
        /// The person: a setting, a sign-in, something on their Mac.
        User = "user",
        /// Time: a limit that lifts, a service that comes back. Janus tries again.
        Wait = "wait",
        /// Janus itself: nothing the person did; they can report it.
        Janus = "janus",
        /// Not known: the tool's own words are all there is.
        Unknown = "unknown",
    }
}

crate::wire_enum! {
    /// A place in the app a button opens.
    pub enum Place {
        /// Settings › 通用.
        General = "general",
        /// Settings › 权限.
        Permissions = "permissions",
        /// Settings › 管家.
        Steward = "steward",
        /// Settings › Agent.
        Agents = "agents",
        /// Settings › 资源库.
        Library = "library",
        /// The steward's sources (上下文 › 信息源).
        StewardSources = "stewardSources",
        /// The steward's wiki.
        StewardWiki = "stewardWiki",
        /// A team preset's form; the item is its id.
        Preset = "preset",
        /// A project's settings; the item is its id.
        Project = "project",
    }
}

/// Where a button takes the person, or what it does.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Target {
    /// A place in the app; `item` is what to show there (an Agent's id, a source's id).
    Open {
        place: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        item: Option<String>,
    },
    /// Do again what failed, as the place it is shown knows how.
    Retry,
    /// Continue the run from where it stopped.
    Resume,
    /// A web page: an install guide, an account's settings.
    Link { url: String },
}

/// Whose logs go with a problem when the person reports it (`Agents::feedback_logs`), besides
/// Janus's own log: the object that failed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Logs {
    /// A run's: the stderr of the processes it started.
    Run { id: String },
    /// An agent's check and login.
    Agent { id: String },
    /// A runtime's install and updates.
    Runtime { id: String },
    /// The steward's sidecar.
    Steward,
}

/// A button: its words, and where it goes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Action {
    pub label: String,
    pub to: Target,
}

/// What went wrong and what to do.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// What failed, where the title says only why; shown above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// What happened, in words the person knows; one short line.
    pub title: String,
    /// What they can do about it: which setting, what to change it to, what to run. Empty only
    /// where the title says it all ("目标不能为空").
    pub fix: String,
    /// The buttons, the main one first; at most two.
    pub actions: Vec<Action>,
    pub owner: Owner,
    /// The tool's or the service's own words, for the details; empty when there are none.
    pub detail: String,
    /// Whose logs go with it when it is reported; none when only Janus's own log tells more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logs: Option<Logs>,
    /// It may be over without the person doing anything, whoever `owner` is: a network that is down
    /// (`net::reach`). For Janus alone: what tells of a failure unasked waits with it a while.
    #[serde(skip)]
    pub may_pass: bool,
}

/// The most of a failure's first line kept as its title.
const TITLE_CHARS: usize = 200;

/// The most of a tool's own words kept for the details.
const DETAIL_CHARS: usize = 2000;

impl Problem {
    pub fn new(owner: Owner, title: impl Into<String>, fix: impl Into<String>) -> Problem {
        Problem {
            context: None,
            title: title.into(),
            fix: fix.into(),
            actions: vec![],
            owner,
            detail: String::new(),
            logs: None,
            may_pass: owner == Owner::Wait,
        }
    }

    /// One that may be over by itself.
    pub fn may_pass(self) -> Problem {
        Problem { may_pass: true, ..self }
    }

    /// Something the person can make right.
    pub fn user(title: impl Into<String>, fix: impl Into<String>) -> Problem {
        Problem::new(Owner::User, title, fix)
    }

    /// Something that passes with time.
    pub fn wait(title: impl Into<String>, fix: impl Into<String>) -> Problem {
        Problem::new(Owner::Wait, title, fix)
    }

    /// A fault of Janus's own: the person did nothing wrong and can report it.
    pub fn janus(title: impl Into<String>, raw: &str, l: Lang) -> Problem {
        let fix = l.pick(
            "这不是你做错了什么。把详细信息反馈给我们，我们来修。",
            "This isn't something you did. Report it with the details and we'll fix it.",
        );
        Problem::new(Owner::Janus, title, fix).detail(raw)
    }

    /// `raw` from a source none of the modules here knows: what was being done as the title, the
    /// words in the details.
    pub fn unknown(title: impl Into<String>, raw: &str, l: Lang) -> Problem {
        let fix =
            l.pick("看不明白原因的话，把详细信息反馈给我们。", "If the reason isn't clear, report the details to us.");
        Problem::new(Owner::Unknown, title, fix).detail(raw)
    }

    /// `raw`, a failure's own words as stored (a run's, a check's, a sync's), as the person can act
    /// on it: what `git` or `net` read in it; else its first line as the title, all of it in the
    /// details, and a way to report it.
    pub fn failure(raw: &str, l: Lang) -> Problem {
        git::failed(raw, l)
            .or_else(|| net::reach(raw, None, l))
            .unwrap_or_else(|| Problem::unknown(clipped(raw.trim().lines().next().unwrap_or_default()), raw, l))
    }

    /// A refusal Janus words itself ("目标不能为空", "记忆 n1 不存在"): the person did something
    /// this state does not allow, and the words already say what.
    pub fn refusal(text: impl Into<String>) -> Problem {
        Problem::user(text, "")
    }

    /// With a button.
    pub fn action(mut self, label: impl Into<String>, to: Target) -> Problem {
        self.actions.push(Action { label: label.into(), to });
        self
    }

    /// With a button to a place in the app.
    pub fn open(self, label: impl Into<String>, place: Place, item: Option<&str>) -> Problem {
        self.action(label, Target::Open { place, item: item.map(str::to_string) })
    }

    /// With the logs that go with it when it is reported.
    pub fn logs(mut self, of: Logs) -> Problem {
        self.logs = Some(of);
        self
    }

    /// With the tool's own words for the details, cut to `DETAIL_CHARS`: its opening (what was
    /// being done) and its end, where a tool says last what went wrong (git's `fatal:`).
    pub fn detail(mut self, raw: &str) -> Problem {
        let raw = raw.trim();
        let count = raw.chars().count();
        self.detail = if count <= DETAIL_CHARS {
            raw.to_string()
        } else {
            let head: String = raw.chars().take(DETAIL_CHARS / 4).collect();
            let tail: String = raw.chars().skip(count - DETAIL_CHARS * 3 / 4).collect();
            format!("{}\n…\n{}", head.trim_end(), tail.trim_start())
        };
        self
    }

    /// For where only words go and there are no details to open or report: the reason those hold,
    /// after the title, in place of being asked to report them. The others stay as they are.
    pub fn without_details(self) -> Problem {
        if !matches!(self.owner, Owner::Unknown | Owner::Janus) {
            return self;
        }
        let rest = self.detail.strip_prefix(&self.title).unwrap_or(&self.detail);
        let why = clipped(rest.trim_start_matches([':', '：', ' ', '\n']).lines().next().unwrap_or_default());
        let title = if why.is_empty() || self.title.contains(&why) {
            self.title
        } else {
            let sep = if self.title.is_ascii() { ": " } else { "：" };
            format!("{}{sep}{why}", self.title)
        };
        Problem { title, fix: String::new(), ..self }
    }

    /// The problem as one line, for where only text goes (a log, the CLI, the steward's tool
    /// answers): the title, then what to do.
    pub fn line(&self) -> String {
        match (self.fix.is_empty(), self.title.ends_with(['。', '.', '！', '？', '!', '?'])) {
            (true, _) => self.title.clone(),
            (false, true) => format!("{} {}", self.title, self.fix),
            (false, false) => {
                let sep = if self.title.is_ascii() { ". " } else { "：" };
                format!("{}{sep}{}", self.title, self.fix)
            }
        }
    }

    /// The problem of an error that went through `anyhow`: the one it carries when it was made
    /// as a `Problem`, else what `git` or `net` read in its words, titled by what was being done
    /// when the error says that; else its first line as the title and the whole chain in the
    /// details.
    pub fn of_error(err: &anyhow::Error, l: Lang) -> Problem {
        if let Some(p) = err.chain().find_map(|e| e.downcast_ref::<Problem>()) {
            return p.clone();
        }
        let whole = format!("{err:#}");
        let top = err.to_string();
        Problem::read(&whole, (whole != top).then_some(top.as_str()), l)
    }

    /// `raw`, a failure's own words as stored (a run's error, a sync's), as the person can act
    /// on it: what `git` or `net` read in it, titled `doing` ("推送失败") when given; else
    /// `doing` with the words in the details, or the words alone when they are Janus's own.
    pub fn read(raw: &str, doing: Option<&str>, l: Lang) -> Problem {
        let known = git::failed(raw, l).or_else(|| net::reach(raw, None, l));
        match (known, doing) {
            (Some(p), Some(doing)) => Problem { title: doing.to_string(), ..p },
            (Some(p), None) => p,
            (None, Some(doing)) => Problem::unknown(doing, raw, l),
            (None, None) => Problem::refusal(raw.trim()),
        }
    }
}

/// A copy of `err` to hand to more than one waiter: the problem it carries kept, else its words.
pub fn copied(err: &anyhow::Error) -> anyhow::Error {
    match err.chain().find_map(|e| e.downcast_ref::<Problem>()) {
        Some(p) => anyhow::Error::new(p.clone()),
        None => anyhow::anyhow!("{err:#}"),
    }
}

/// `line`, cut to `TITLE_CHARS`.
fn clipped(line: &str) -> String {
    match line.char_indices().nth(TITLE_CHARS) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.line())
    }
}

impl std::error::Error for Problem {}

/// The words for "open settings › X", as every button says them.
pub fn open_label(place: Place, l: Lang) -> String {
    let at = match place {
        Place::General => l.pick("设置 › 通用", "Settings › General"),
        Place::Permissions => l.pick("设置 › 权限", "Settings › Permissions"),
        Place::Steward => l.pick("设置 › 管家", "Settings › Steward"),
        Place::Agents => l.pick("设置 › Agent", "Settings › Agents"),
        Place::Library => l.pick("设置 › 资源库", "Settings › Library"),
        Place::StewardSources => l.pick("信息源", "Sources"),
        Place::StewardWiki => "Wiki",
        Place::Preset => l.pick("团队预设", "Team Preset"),
        Place::Project => l.pick("项目设置", "Project Settings"),
    };
    tr!(l, "去{at}", "Open {at}")
}

/// Whether `raw`, lowercased, holds any of `words`.
pub fn says(raw: &str, words: &[&str]) -> bool {
    let lower = raw.to_lowercase();
    words.iter().any(|w| lower.contains(w))
}

/// The HTTP status a tool put first in its error (`404 {…}`, `Error: 401 status code`), when it did.
pub fn status(raw: &str) -> Option<u16> {
    let rest = raw.trim_start();
    let rest = rest.strip_prefix("Error:").map_or(rest, str::trim_start);
    let code = rest.get(..3)?;
    let after = rest[3..].chars().next();
    (code.bytes().all(|b| b.is_ascii_digit()) && after.is_none_or(|c| !c.is_ascii_digit()))
        .then(|| code.parse().ok())
        .flatten()
        .filter(|c| (100..600).contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_reads_as_one_line_and_serializes_its_buttons() {
        let p = Problem::user("模型接口的地址不对", "把地址末尾的 /v1 去掉。")
            .open("去设置 › 管家", Place::Steward, None)
            .action("重试", Target::Retry)
            .detail("404 {}");
        assert_eq!(p.line(), "模型接口的地址不对：把地址末尾的 /v1 去掉。");
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["owner"], "user");
        assert!(v.get("logs").is_none(), "a problem of no object names no logs: {v}");
        let run = serde_json::to_value(p.clone().logs(Logs::Run { id: "r1".into() })).unwrap();
        assert_eq!(run["logs"], serde_json::json!({ "kind": "run", "id": "r1" }));
        assert_eq!(serde_json::to_value(Logs::Steward).unwrap(), serde_json::json!({ "kind": "steward" }));
        assert_eq!(v["actions"][0]["to"], serde_json::json!({ "kind": "open", "place": "steward" }));
        assert_eq!(v["actions"][1]["to"]["kind"], "retry");
        assert_eq!(Problem::refusal("目标不能为空").line(), "目标不能为空");
        assert_eq!(
            Problem::user("The key was refused.", "Enter it again.").line(),
            "The key was refused. Enter it again."
        );
    }

    #[test]
    fn without_details_the_reason_is_in_the_title() {
        let said = |p: Problem| p.without_details().line();
        let call = Problem::unknown("管家调用模型失败", "400 {\"error\":\"bad tools\"}\nat line 3", Lang::Zh);
        assert_eq!(said(call), "管家调用模型失败：400 {\"error\":\"bad tools\"}");
        let err = anyhow::anyhow!("disk is full").context("Writing the page failed");
        assert_eq!(said(Problem::of_error(&err, Lang::En)), "Writing the page failed: disk is full");
        assert_eq!(said(Problem::failure("just this", Lang::En)), "just this");
        let known = Problem::user("模型接口拒绝了密钥", "重新填密钥。").detail("401 sk-1");
        assert_eq!(said(known), "模型接口拒绝了密钥：重新填密钥。", "one that says what to do keeps it");
    }

    /// Every button that opens a place in settings names it the same way, in either language.
    #[test]
    fn each_place_opens_by_its_name() {
        assert_eq!(open_label(Place::General, Lang::Zh), "去设置 › 通用");
        assert_eq!(open_label(Place::Agents, Lang::En), "Open Settings › Agents");
        assert_eq!(open_label(Place::StewardWiki, Lang::En), "Open Wiki");
        let places = [
            Place::General,
            Place::Permissions,
            Place::Steward,
            Place::Agents,
            Place::Library,
            Place::StewardSources,
            Place::StewardWiki,
            Place::Preset,
            Place::Project,
        ];
        for lang in [Lang::Zh, Lang::En] {
            let names: std::collections::HashSet<String> = places.iter().map(|p| open_label(*p, lang)).collect();
            assert_eq!(names.len(), places.len(), "{names:?}");
        }
    }

    #[test]
    fn an_error_keeps_the_problem_it_was_made_as() {
        let made = Problem::user("找不到 Claude Code", "先装上它。");
        let err = anyhow::Error::new(made.clone()).context("开始检查");
        assert_eq!(Problem::of_error(&err, Lang::Zh), made);
        let plain = anyhow::anyhow!("目标不能为空");
        assert_eq!(Problem::of_error(&plain, Lang::Zh), Problem::refusal("目标不能为空"));
        let chained = anyhow::anyhow!("fatal: bad object").context("读提交失败");
        let p = Problem::of_error(&chained, Lang::Zh);
        assert!(p.title == "读提交失败" && p.owner == Owner::Unknown && p.detail.contains("bad object"), "{p:?}");
        let net =
            anyhow::anyhow!("error sending request: dns error: failed to lookup address").context("连不上更新服务器");
        let p = Problem::of_error(&net, Lang::Zh);
        assert!(p.title == "连不上更新服务器" && p.fix.contains("网络"), "{p:?}");
    }

    /// Long words keep their opening and their end, where the reason is.
    #[test]
    fn long_details_keep_their_end() {
        let raw = format!("Preparing worktree\n{}\nfatal: No space left on device", "x".repeat(5000));
        let d = Problem::unknown("建副本失败", &raw, Lang::Zh).detail;
        assert!(d.starts_with("Preparing worktree") && d.ends_with("fatal: No space left on device"), "{d}");
        assert!(d.contains("\n…\n") && d.chars().count() <= DETAIL_CHARS + 3, "{}", d.chars().count());
        assert_eq!(Problem::unknown("t", " short ", Lang::Zh).detail, "short");
    }

    #[test]
    fn a_status_is_read_only_where_a_tool_puts_it() {
        assert_eq!(status("404 {\"error\":1}"), Some(404));
        assert_eq!(status("Error: 401 status code (no body)"), Some(401));
        assert_eq!(status("4040 tokens"), None);
        assert_eq!(status("timeout"), None);
    }
}
