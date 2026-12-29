//! The logs a reported problem takes to GitHub (`/api/feedback/logs`): the end of Janus's own log and of the logs of
//! what failed (`problem::Logs`), with every credential Janus keeps, anything shaped like a token
//! and the person's home folder taken out. The app puts them in the new-issue page it opens; the
//! person reads them there before submitting, and nothing leaves the Mac without that.

use crate::Agents;
use anyhow::{Result, anyhow};
use janus_base::lang::Lang;
use janus_base::paths::{self, Written};
use janus_base::problem::Logs;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use std::path::{Path, PathBuf};

/// Lines kept from the end of each log.
const LINES: usize = 40;
/// Lines kept from the end of Janus's own log, which says the most.
const JANUS_LINES: usize = 60;
/// The newest of a run's logs kept: one per process it started, and a run may start dozens.
const RUN_LOGS: usize = 4;
/// The most of one line kept.
const LINE_CHARS: usize = 400;
/// The shortest credential taken out by its value: shorter ones would take out ordinary words.
const SECRET_CHARS: usize = 8;
/// What a credential becomes.
const HIDDEN: &str = "<secret>";
/// How tokens of the services agents talk to begin; what follows such a start is taken out.
const TOKEN_STARTS: &[&str] = &["sk-", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "xoxb-", "xoxp-", "AKIA"];
/// Words after which a credential follows (`Bearer <token>`, `api_key=<key>`).
const TOKEN_AFTER: &[&str] =
    &["bearer ", "token=", "token: ", "api_key=", "apikey=", "secret=", "password=", "authorization: "];

impl Agents {
    /// The logs that go with a reported problem: those of `of`, then Janus's own, the end of
    /// each, as a folded Markdown section for the issue's body. Empty when there are none.
    pub fn feedback_logs(&self, of: Option<&Logs>, l: Lang) -> Result<String> {
        let layout = &self.k.cfg.layout;
        let mut files: Vec<(PathBuf, usize)> = match of {
            None => vec![],
            Some(Logs::Run { id }) => {
                let row = self.k.db.record(id)?.ok_or_else(|| anyhow!("任务 {id} 不存在"))?;
                newest(&row.kind.dirs(layout, &row.id).logs, RUN_LOGS).into_iter().map(|p| (p, LINES)).collect()
            }
            Some(Logs::Agent { id }) => {
                self.agent(id)?;
                let dir = layout.agent_logs(id);
                vec![(dir.join("check.log"), LINES)]
            }
            Some(Logs::Runtime { id }) => {
                if !crate::runtimes::has_log(id) {
                    return Err(anyhow!("没有这个运行组件：{id}"));
                }
                vec![(layout.runtime_log(id), LINES)]
            }
            Some(Logs::Steward) => vec![(layout.steward_log(), LINES)],
        };
        files.push((layout.janus_log(), JANUS_LINES));

        let hide = Hide::new(&layout.secrets(), &self.k.cfg.host_home);
        let logs = layout.logs();
        let sections: Vec<String> = files
            .iter()
            .filter_map(|(path, lines)| {
                let tail = janus_base::util::file_tail(path, *lines);
                if tail.trim().is_empty() {
                    return None;
                }
                let name = path.name_from(&logs).unwrap_or_else(|| path.written());
                let text = tail.lines().map(|line| hide.line(line)).collect::<Vec<_>>().join("\n");
                Some(format!("`logs/{name}`\n\n````text\n{text}\n````"))
            })
            .collect();
        if sections.is_empty() {
            return Ok(String::new());
        }
        let summary = tr!(l, "日志（最后几行，已去掉凭据）", "Logs (the last lines, credentials taken out)");
        Ok(format!("<details><summary>{summary}</summary>\n\n{}\n\n</details>", sections.join("\n\n")))
    }
}

/// The `n` most recently written files right in `dir`.
fn newest(dir: &Path, n: usize) -> Vec<PathBuf> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((meta.modified().ok()?, e.path()))
        })
        .collect();
    files.sort_by_key(|a| std::cmp::Reverse(a.0));
    files.into_iter().take(n).map(|(_, p)| p).collect()
}

/// What is taken out of a log line before it leaves the Mac.
struct Hide {
    /// Every credential Janus keeps, the longest first so that one inside another goes whole.
    secrets: Vec<String>,
    /// The person's home folder, said as `~`, in every spelling.
    home: Vec<String>,
}

impl Hide {
    fn new(secrets: &Path, home: &Path) -> Hide {
        let mut values = vec![];
        kept_values(secrets, &mut values);
        values.retain(|v| v.chars().count() >= SECRET_CHARS);
        values.sort_unstable_by_key(|v| std::cmp::Reverse(v.len()));
        values.dedup();
        // Without the separator: it may end a line.
        let ways = paths::spellings(&home.written());
        let home = ways.iter().map(|w| paths::without_end(w).to_string()).filter(|w| w.len() > 1).collect();
        Hide { secrets: values, home }
    }

    /// `line` with the credentials and the home folder taken out, then cut to `LINE_CHARS`: cut
    /// first, a credential at the end would go out in part.
    fn line(&self, line: &str) -> String {
        let mut out = line.to_string();
        for s in &self.secrets {
            out = out.replace(s.as_str(), HIDDEN);
        }
        out = tokens(&out);
        for home in &self.home {
            out = out.replace(home, "~");
        }
        match out.char_indices().nth(LINE_CHARS) {
            Some((at, _)) => format!("{}…", &out[..at]),
            None => out,
        }
    }
}

/// Every value kept under `dir`, the secrets folder: each string in its JSON files, and the
/// whole of any other file (the local token).
fn kept_values(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            kept_values(&path, out);
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) => strings(&v, out),
            Err(_) => out.push(text.trim().to_string()),
        }
    }
}

fn strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => out.push(s.trim().to_string()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        serde_json::Value::Object(m) => m.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// Whether `c` can be part of a token.
fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '+' | '=')
}

/// `line` with what looks like a credential taken out: a word starting as a service's tokens do,
/// and the word after `Bearer`, `token=` and the like.
pub(crate) fn tokens(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut cut: Vec<(usize, usize)> = vec![];
    for start in TOKEN_STARTS {
        for (at, _) in line.match_indices(start) {
            let fresh = line[..at].chars().next_back().is_none_or(|c| !token_char(c));
            let end = at + line[at..].find(|c: char| !token_char(c)).unwrap_or(line.len() - at);
            if fresh && end - at >= start.len() + SECRET_CHARS {
                cut.push((at, end));
            }
        }
    }
    for after in TOKEN_AFTER {
        for (at, _) in lower.match_indices(after) {
            let from = at + after.len();
            let from = from + line[from..].len() - line[from..].trim_start_matches(['"', '\'']).len();
            let end = from + line[from..].find(|c: char| !token_char(c)).unwrap_or(line.len() - from);
            if end - from >= SECRET_CHARS {
                cut.push((from, end));
            }
        }
    }
    cut.sort_unstable();
    let mut out = String::with_capacity(line.len());
    let mut done = 0;
    for (from, end) in cut {
        if from < done {
            done = done.max(end);
            continue;
        }
        out.push_str(&line[done..from]);
        out.push_str(HIDDEN);
        done = end;
    }
    out.push_str(&line[done..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::{resolved_dir, write};

    /// Tokens are taken out by their shape and by the word before them; ordinary words stay.
    #[test]
    fn a_token_is_taken_out_by_its_shape() {
        assert_eq!(tokens("key sk-abcdefgh12345 refused"), "key <secret> refused");
        assert_eq!(tokens("Authorization: Bearer abc.def-ghi_jkl"), "Authorization: Bearer <secret>");
        assert_eq!(tokens("url?token=\"0123456789abcdef\"&x=1"), "url?token=\"<secret>\"&x=1");
        assert_eq!(tokens("task-sk-1 and desk-top"), "task-sk-1 and desk-top");
        assert_eq!(tokens("sk-short"), "sk-short");
        assert_eq!(tokens("数据从版本 91 升级到 96"), "数据从版本 91 升级到 96");
    }

    /// The logs of the steward and Janus's own go out as their ends, without the steward's key,
    /// anything shaped like a token or the home folder; a run or an agent that does not exist
    /// is refused rather than read by its id.
    #[test]
    fn reported_logs_leave_credentials_and_the_home_folder_behind() {
        let app = crate::testkit::agents(&resolved_dir("reported_logs_leave_credentials"));
        let layout = &app.k.cfg.layout;
        // The steward keeps its key in the secrets folder, as every credential Janus keeps.
        write(&layout.secrets().join("steward.json"), r#"{"key": "sk-secret-key-123"}"#);
        let home = app.k.cfg.host_home.display().to_string();
        write(&layout.steward_log(), "wake failed: 401 for key sk-secret-key-123\n");
        let early: String = (0..100).map(|i| format!("line {i}\n")).collect();
        write(&layout.janus_log(), &format!("{early}reading {home}/proj/a.rs with ghp_0123456789abcdefghij\n"));

        let text = app.feedback_logs(Some(&Logs::Steward), Lang::Zh).unwrap();
        assert!(text.starts_with("<details><summary>日志"), "{text}");
        assert!(text.contains("`logs/steward.log`") && text.contains("`logs/janus.log`"), "{text}");
        assert!(text.contains("wake failed: 401 for key <secret>"), "{text}");
        assert!(text.contains("reading ~/proj/a.rs with <secret>"), "{text}");
        assert!(!text.contains("sk-secret-key-123") && !text.contains(&home), "{text}");
        assert!(!text.contains("line 0\n") && text.contains("line 99"), "only the end of a log goes: {text}");

        let own = app.feedback_logs(None, Lang::En).unwrap();
        assert!(own.contains("Logs (") && !own.contains("steward.log"), "{own}");
        assert!(app.feedback_logs(Some(&Logs::Run { id: "../../x".into() }), Lang::Zh).is_err());
        assert!(app.feedback_logs(Some(&Logs::Agent { id: "../x".into() }), Lang::Zh).is_err());
        assert!(app.feedback_logs(Some(&Logs::Runtime { id: "nope".into() }), Lang::Zh).is_err());
    }
}
