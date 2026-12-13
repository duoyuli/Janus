//! What the composer offers while the person types: the agent's slash commands after `/` at the
//! start, grouped by where they come from and ranked as Lody ranks them, and working-directory files after
//! `@` as the last word; each with the draft it leaves when picked, the arguments a picked command
//! still takes, and why a draft naming no command cannot go.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_composer

use super::aside::Command;
use crate::base::lang::{Lang, tr};
use serde::Serialize;

/// The word being typed at the end of a draft, when it asks for a suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asking {
    /// `/re` at the start, no space yet.
    Command(String),
    /// `@sr` as the last word.
    File(String),
}

pub fn asking(draft: &str) -> Option<Asking> {
    if let Some(name) = draft.strip_prefix('/')
        && !draft.chars().any(char::is_whitespace)
    {
        return Some(Asking::Command(name.to_string()));
    }
    let last = draft.split(char::is_whitespace).next_back().unwrap_or("");
    last.strip_prefix('@').map(|f| Asking::File(f.to_string()))
}

/// The draft with the word being typed replaced by the pick, and a space to go on typing.
pub fn complete(draft: &str, pick: &Asking) -> String {
    match pick {
        Asking::Command(name) => format!("/{name} "),
        Asking::File(path) => {
            let cut = draft.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
            format!("{}@{path} ", &draft[..cut])
        }
    }
}

/// How well a command matches what follows `/`: lower is better.
type Score = (u8, usize, usize);

/// How `c` matches the lowercase `q`, in Lody's tiers: the name itself, a prefix of it, a prefix
/// of one of its words (after `-` `_` `/` `:` `.`), anywhere in it, its letters in order, and last
/// only the description. Within a tier the earlier and the shorter match wins.
fn score(c: &Command, q: &str) -> Option<Score> {
    let n = c.name.to_lowercase();
    let len = n.chars().count();
    if n == q {
        return Some((0, 0, len));
    }
    if n.starts_with(q) {
        return Some((1, 0, len));
    }
    let words: Vec<&str> = n.split(|ch: char| "-_/:. ".contains(ch)).filter(|w| !w.is_empty()).collect();
    if let Some(w) = words.iter().position(|w| w.starts_with(q)) {
        return Some((2, w, len));
    }
    if let Some(at) = n.find(q) {
        return Some((3, n[..at].chars().count(), len));
    }
    let mut rest = q.chars().peekable();
    for ch in n.chars() {
        if rest.peek() == Some(&ch) {
            rest.next();
        }
    }
    if rest.peek().is_none() {
        return Some((4, 0, len));
    }
    if c.description.to_lowercase().contains(q) {
        return Some((5, 0, len));
    }
    None
}

/// The entries whose command (`command`) matches what follows `/`, best first (`score`), each
/// with its score; nothing typed yet keeps the order they came in.
fn ranked_with<T>(entries: Vec<T>, command: impl Fn(&T) -> &Command, query: &str) -> Vec<(T, Score)> {
    let q = query.to_lowercase();
    let mut scored: Vec<(T, Score)> =
        entries.into_iter().filter_map(|e| score(command(&e), &q).map(|s| (e, s))).collect();
    if !q.is_empty() {
        scored.sort_by_key(|(_, s)| *s);
    }
    scored
}

/// The arguments still to write after a command picked from the list: its hint, shown grey after
/// `/name ` until the person types on.
pub fn argument_hint(draft: &str, commands: &[Command]) -> Option<String> {
    let name = draft.strip_prefix('/')?.strip_suffix(' ')?;
    if draft.matches(' ').count() != 1 {
        return None;
    }
    commands.iter().find(|c| c.name == name && !c.hint.is_empty()).map(|c| c.hint.clone())
}

/// Whose list the composer's commands are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// The open session's.
    Now,
    /// The conversation's last session's, which has closed: reopened, it may offer others.
    Before,
    /// The conversation's session has offered none yet: the newest list its Agent offered in any
    /// run on this Mac.
    Elsewhere,
}

/// The slash commands a conversation's composer offers, and whose list they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub commands: Vec<Command>,
    pub said: Said,
}

impl Menu {
    /// Above a list that is not the open session's own: it may change once a session is open.
    // @project-doc docs/architecture/20261213-macos_session_card.md#session_composer
    fn note(&self, l: Lang) -> Option<String> {
        match self.said {
            Said::Now => None,
            Said::Before => {
                Some(l.pick("上次会话的命令，接上后可能有变", "From the last session; may change once it reopens"))
            }
            Said::Elsewhere => Some(l.pick(
                "这个 Agent 上次会话的命令，会话打开后可能有变",
                "From this Agent's last session; may change once this one opens",
            )),
        }
        .map(str::to_string)
    }
}

crate::base::wire::wire_enum! {
    /// Where a command in the menu comes from, as Janus sorts them: the Agent's own commands,
    /// the skills it offers as commands, and Janus's own.
    pub enum Source {
        Agent = "agent",
        Skill = "skill",
        Janus = "janus",
    }
}

impl Source {
    /// The heading over its group.
    fn heading(self, l: Lang) -> &'static str {
        match self {
            Source::Agent => l.pick("Agent 命令", "Agent commands"),
            Source::Skill => l.pick("Agent Skill", "Agent skills"),
            Source::Janus => l.pick("Janus 命令", "Janus commands"),
        }
    }

    /// Grey after each row's name; never matched against.
    fn from(self) -> &'static str {
        match self {
            Source::Agent => "Agent",
            Source::Skill => "Skill",
            Source::Janus => "Janus",
        }
    }
}

crate::base::wire::wire_enum! {
    /// A command Janus answers itself, in the app, without sending anything to the Agent: what
    /// reaches this session from the resource library.
    pub enum JanusCommand {
        Mcp = "mcp",
        Skills = "skills",
    }
}

impl JanusCommand {
    /// The name typed after `/`.
    fn name(self) -> String {
        format!("janus:{}", self.as_str())
    }

    fn command(self, l: Lang) -> Command {
        let description = match self {
            JanusCommand::Mcp => {
                l.pick("看这个会话经 Janus 接入的 MCP 服务器", "See the MCP servers Janus gives this session")
            }
            JanusCommand::Skills => l.pick("看这个会话拿到的 Skill", "See the skills this session was given"),
        };
        Command { name: self.name(), description: description.into(), hint: String::new(), skill: false }
    }

    /// The Janus command `draft` is, typed whole: `/janus:mcp`, spaces after it allowed.
    fn typed(draft: &str) -> Option<JanusCommand> {
        let name = draft.strip_prefix('/')?.trim_end();
        JanusCommand::ALL.iter().copied().find(|c| c.name() == name)
    }
}

/// The most rows one group lists.
const PER_GROUP: usize = 30;

/// One suggestion.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Suggestion {
    /// `/review`, `@src/main.rs`.
    pub label: String,
    pub detail: String,
    /// The heading above this row, when it starts a group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Where a command comes from, and that in grey after its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Picking it opens what this Janus command shows instead of writing it into the draft.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub janus: Option<JanusCommand>,
    /// The draft once this row is picked.
    pub completion: String,
}

/// What the composer offers for a draft.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Suggestions {
    pub rows: Vec<Suggestion>,
    /// The arguments a command picked from the list still takes.
    pub ghost: Option<String>,
    /// Over the commands, when they are not the open session's own (`Menu::note`).
    pub note: Option<String>,
    /// Why the draft cannot be sent: it starts with `/` but names no command of the list.
    pub blocked: Option<String>,
    /// The draft is this Janus command: sending it opens what it shows, and nothing is sent.
    pub janus: Option<JanusCommand>,
}

/// The suggestions for `draft` given the commands of `menu`; `files` finds the working-directory files
/// whose path contains what follows `@`, best first.
pub fn suggestions(menu: &Menu, draft: &str, l: Lang, files: impl FnOnce(&str) -> Vec<String>) -> Suggestions {
    let commands = &menu.commands;
    let ghost = argument_hint(draft, commands);
    let mut note = None;
    let rows = match asking(draft) {
        Some(Asking::Command(q)) => {
            let rows = command_rows(commands, draft, &q, l);
            if rows.iter().any(|r| r.source != Some(Source::Janus)) {
                note = menu.note(l);
            }
            rows
        }
        Some(Asking::File(q)) => files(&q)
            .into_iter()
            .take(8)
            .map(|f| Suggestion {
                label: format!("@{f}"),
                detail: String::new(),
                group: None,
                source: None,
                from: None,
                janus: None,
                completion: complete(draft, &Asking::File(f)),
            })
            .collect(),
        None => vec![],
    };
    if rows.is_empty() {
        note = None;
    }
    let janus = JanusCommand::typed(draft);
    let blocked = if janus.is_some() { None } else { blocked(commands, draft, l) };
    Suggestions { rows, ghost, note, blocked, janus }
}

/// A command in the menu, and the Janus command it is, if it is one.
type Entry<'a> = (&'a Command, Option<JanusCommand>);

/// The commands matching `q`, one group per source: the group holding the best match first
/// (nothing typed keeps `Source` order), each group best first and at most `PER_GROUP` long, with
/// headings once more than one group shows.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_composer
fn command_rows(commands: &[Command], draft: &str, q: &str, l: Lang) -> Vec<Suggestion> {
    let janus: Vec<(Command, JanusCommand)> = JanusCommand::ALL.iter().map(|&c| (c.command(l), c)).collect();
    // Janus's own beside the Agent's: an Agent's `/mcp` and `/janus:mcp` both list.
    let of = |s: Source| -> Vec<Entry<'_>> {
        match s {
            Source::Janus => janus.iter().map(|(c, j)| (c, Some(*j))).collect(),
            _ => commands.iter().filter(|c| c.skill == (s == Source::Skill)).map(|c| (c, None)).collect(),
        }
    };
    let mut groups: Vec<(Source, Vec<(Entry<'_>, Score)>)> =
        Source::ALL.iter().map(|&s| (s, ranked_with(of(s), |(c, _)| c, q))).filter(|(_, g)| !g.is_empty()).collect();
    if !q.is_empty() {
        groups.sort_by_key(|(_, g)| g.iter().map(|(_, s)| *s).min());
    }
    let headed = groups.len() > 1;
    groups
        .into_iter()
        .flat_map(|(source, g)| {
            g.into_iter().take(PER_GROUP).enumerate().map(move |(i, ((c, janus), _))| {
                let mut detail = vec![c.description.clone()];
                if !c.hint.is_empty() {
                    detail.push(tr!(l, "参数：{}", "Parameters: {}", c.hint));
                }
                detail.retain(|d| !d.is_empty());
                Suggestion {
                    label: format!("/{}", c.name),
                    detail: detail.join(" · "),
                    group: (headed && i == 0).then(|| source.heading(l).to_string()),
                    source: Some(source),
                    from: Some(source.from().to_string()),
                    janus,
                    completion: complete(draft, &Asking::Command(c.name.clone())),
                }
            })
        })
        .collect()
}

/// Why `draft` cannot go: it starts with `/` and reads as a command (`text::is_command`, so not
/// a path like `/Users/…`), but its name is none of `commands`. Without a list nothing is checked.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_composer
fn blocked(commands: &[Command], draft: &str, l: Lang) -> Option<String> {
    let name = draft.strip_prefix('/')?.split_whitespace().next()?;
    if commands.is_empty() || !crate::base::text::is_command(draft) || commands.iter().any(|c| c.name == name) {
        return None;
    }
    Some(
        l.pick(
            "没有这个命令，想发普通消息就在 / 前加空格",
            "No such command. To send it as a message, put a space before the /",
        )
        .to_string(),
    )
}
