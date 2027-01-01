//! What a chat's agent runs in the background: the row over the composer while it runs, and the line each
//! command leaves in the conversation once it is over.

use super::lines::{CallState, ToolLine};
use super::text;
use janus_agents::kinds::background::HowEnded;
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde::Serialize;
use serde_json::Value;

/// What runs in the background now, as its conversation shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    /// `2 个命令在后台运行`.
    pub title: String,
    pub commands: Vec<Command>,
}

/// One command that runs in the background. What it wrote last is in the conversation's live preview, by `id`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub command: String,
    /// Since when it runs (ms): the client counts from it.
    pub since: i64,
    /// Its agent can stop this one and leave the others.
    pub can_stop: bool,
}

/// What the fold keeps of them while the events go by.
#[derive(Clone, Debug, Default)]
pub(super) struct BackgroundFold(Vec<(String, Command)>);

impl BackgroundFold {
    pub(super) fn apply(&mut self, e: &Event, d: &Value) {
        let id = text(&d["id"]);
        match e.kind() {
            EventKind::BackgroundStarted => {
                let since = d["since"].as_i64().unwrap_or(e.ts);
                let command =
                    Command { id, command: typed(&text(&d["command"])), since, can_stop: d["canStop"] == true };
                self.0.push((e.actor.clone(), command));
            }
            EventKind::BackgroundEnded => self.0.retain(|(who, c)| *who != e.actor || c.id != id),
            _ => {}
        }
    }

    /// What `member`'s own session runs; none without one.
    pub(super) fn running(&self, member: Option<&str>, l: Lang) -> Option<Running> {
        let of = |(who, c): &(String, Command)| (Some(who.as_str()) == member).then(|| c.clone());
        let commands: Vec<Command> = self.0.iter().filter_map(of).collect();
        let n = commands.len();
        let title = match n {
            0 => return None,
            1 => l.pick("1 个命令在后台运行", "1 command running in the background").into(),
            _ => tr!(l, "{n} 个命令在后台运行", "{n} commands running in the background"),
        };
        Some(Running { title, commands })
    }
}

/// The line of a command that is over, from `line`, as the call of one that ran in the turn reads.
pub(super) fn ended(line: ToolLine, d: &Value, l: Lang) -> ToolLine {
    let how = d["how"].as_str().and_then(HowEnded::parse).unwrap_or(HowEnded::Over);
    let word = |zh: &'static str, en: &'static str, tone: Tone| Some(Pill { text: l.pick(zh, en).into(), tone });
    let (state, badge) = match how {
        // The exit code says more than that it failed, or that it is done.
        HowEnded::Completed => (CallState::Done, line.badge),
        HowEnded::Failed => {
            let code = d["exit"].as_i64().filter(|c| *c > 0);
            let failed = match code {
                Some(n) => {
                    Some(Pill { text: tr!(l, "失败 · 退出码 {n}", "Failed · exit code {n}"), tone: Tone::Red })
                }
                None => word("失败", "Failed", Tone::Red),
            };
            (CallState::Failed, failed)
        }
        HowEnded::Stopped => (CallState::Cancelled, word("已停止", "Stopped", Tone::Gray)),
        HowEnded::Over => (CallState::Done, None),
        HowEnded::Closed => (CallState::Cancelled, word("随会话关闭而结束", "Ended with its session", Tone::Gray)),
        HowEnded::Lost => (CallState::Cancelled, word("Janus 重启后已经不在了", "Gone: Janus restarted", Tone::Amber)),
    };
    let verb = match how {
        HowEnded::Completed | HowEnded::Failed | HowEnded::Over => l.pick("后台运行完", "Finished in the background"),
        HowEnded::Stopped | HowEnded::Closed | HowEnded::Lost => l.pick("后台运行过", "Ran in the background"),
    };
    ToolLine { verb: verb.into(), what: typed(&line.what), state, badge, ..line }
}

/// `command` without the shell Codex names around it (`/bin/zsh -lc '…'`).
fn typed(command: &str) -> String {
    let inner = || {
        let (shell, rest) = command.split_once(" -lc ").or_else(|| command.split_once(" -c "))?;
        let inner = rest.strip_prefix('\'')?.strip_suffix('\'')?;
        matches!(shell.rsplit('/').next()?, "sh" | "bash" | "zsh").then(|| inner.replace(r"'\''", "'"))
    };
    inner().unwrap_or_else(|| command.to_string())
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn a_command_reads_as_it_was_typed() {
        for (told, read) in [
            ("/bin/zsh -lc 'npm run dev'", "npm run dev"),
            (r"bash -c 'echo '\''a'\'' b'", "echo 'a' b"),
            ("/bin/zsh -lc ls", "/bin/zsh -lc ls"),
            ("git log -c 'x'", "git log -c 'x'"),
        ] {
            assert_eq!(typed(told), read);
        }
    }
}
