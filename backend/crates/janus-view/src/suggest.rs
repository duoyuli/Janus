//! What the composer offers while the person types: the agent's slash commands after `/` at the
//! start, grouped by where they come from and ranked as Lody ranks them, and working-directory files after
//! `@` as the last word; each with the draft it leaves when picked, the arguments a picked command
//! still takes, and why a draft naming no command cannot go.

use super::aside::Command;
use janus_base::lang::Lang;
use janus_base::search::{self, Hit};
use janus_base::tr;
use janus_session::acp::mentions::{self, Found, Typing};
use serde::Serialize;

/// What is written so far, before and after the caret.
#[derive(Clone, Copy, Debug, Default)]
pub struct Draft<'a> {
    pub before: &'a str,
    pub after: &'a str,
}

impl Draft<'_> {
    fn whole(&self) -> String {
        format!("{}{}", self.before, self.after)
    }
}

/// The word being typed in a draft, when it asks for a suggestion.
#[derive(Debug, PartialEq, Eq)]
pub enum Asking {
    /// `/re` at the start, no space yet.
    Command(String),
    /// `@sr` at the caret.
    File(Typing),
}

pub fn asking(draft: &Draft) -> Option<Asking> {
    let whole = draft.whole();
    if let Some(name) = whole.strip_prefix('/')
        && !whole.chars().any(char::is_whitespace)
    {
        return Some(Asking::Command(name.to_string()));
    }
    mentions::typing(draft.before, draft.after).map(Asking::File)
}

/// `draft` with the file being typed replaced by `path`, and where the caret goes: after a space, to go on
/// writing. A folder is left open, without the space, to go on into it; picked again as it stands, it is meant
/// itself.
fn with_file(draft: &Draft, typed: &Typing, path: &str) -> (String, usize) {
    let (start, rest) = (&draft.before[..typed.at], &draft.after[typed.over..]);
    if path.ends_with('/') && typed.file != path {
        let start = format!("{start}{}", mentions::open(path));
        return (format!("{start}{rest}"), utf16(&start));
    }
    let start = format!("{start}{} ", mentions::written(path));
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    (format!("{start}{rest}"), utf16(&start))
}

/// How long `text` is as the apps count it.
fn utf16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// How well a command matches what follows `/`: lower is better. By its name, and last only by its
/// description (`None` of a name); the shorter one of two that match alike.
type Score = (bool, Option<Hit>, usize);

/// How `c` matches the lowercase `q`.
fn score(c: &Command, q: &str) -> Option<Score> {
    let n = c.name.to_lowercase();
    let len = n.chars().count();
    match search::hit(&n, q) {
        // Which letters are between is no matter for names this short.
        Some(Hit::Letters(_)) => Some((false, Some(Hit::Letters(0)), len)),
        Some(hit) => Some((false, Some(hit), len)),
        None => c.description.to_lowercase().contains(q).then_some((true, None, len)),
    }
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

janus_base::wire_enum! {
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

janus_base::wire_enum! {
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

/// The most files listed at a time: the rest are a letter away.
pub const FILES: usize = 8;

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
    /// Where the caret is in it then, in UTF-16 units.
    pub caret: usize,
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

/// What a file of the project that is not in the copy worked in says beside its name.
fn outside(l: Lang) -> &'static str {
    l.pick("副本里没有，引用你文件夹里的", "Not in the copy; links to the one in your folder")
}

/// The files matching the one typed in `draft`, as `files` finds them.
fn file_rows(draft: &Draft, typed: &Typing, l: Lang, files: impl FnOnce(&str) -> Vec<Found>) -> Vec<Suggestion> {
    let row = |f: Found| {
        let (completion, caret) = with_file(draft, typed, &f.path);
        Suggestion {
            label: format!("@{}", f.path),
            detail: if f.outside { outside(l).to_string() } else { String::new() },
            group: None,
            source: None,
            from: None,
            janus: None,
            completion,
            caret,
        }
    };
    files(&typed.file).into_iter().take(FILES).map(row).collect()
}

/// What is offered where nothing is open yet: the files of the project it is for. Which commands there
/// will be is the session's to say.
pub fn of_files(draft: &Draft, l: Lang, files: impl FnOnce(&str) -> Vec<Found>) -> Suggestions {
    let typed = mentions::typing(draft.before, draft.after);
    let rows = typed.map(|t| file_rows(draft, &t, l, files)).unwrap_or_default();
    Suggestions { rows, ..Suggestions::default() }
}

/// The suggestions for `draft` given the commands of `menu`; `files` finds the working-directory files
/// that match what follows `@`, best first.
pub fn suggestions(menu: &Menu, draft: &Draft, l: Lang, files: impl FnOnce(&str) -> Vec<Found>) -> Suggestions {
    let commands = &menu.commands;
    let asking = asking(draft);
    let whole = draft.whole();
    let ghost = argument_hint(&whole, commands);
    let mut note = None;
    let rows = match asking {
        Some(Asking::Command(q)) => {
            let rows = command_rows(commands, &q, l);
            if rows.iter().any(|r| r.source != Some(Source::Janus)) {
                note = menu.note(l);
            }
            rows
        }
        Some(Asking::File(typed)) => file_rows(draft, &typed, l, files),
        None => vec![],
    };
    if rows.is_empty() {
        note = None;
    }
    let janus = JanusCommand::typed(&whole);
    let blocked = if janus.is_some() { None } else { blocked(commands, &whole, l) };
    Suggestions { rows, ghost, note, blocked, janus }
}

/// A command in the menu, and the Janus command it is, if it is one.
type Entry<'a> = (&'a Command, Option<JanusCommand>);

/// The commands matching `q`, one group per source: the group holding the best match first
/// (nothing typed keeps `Source` order), each group best first and at most `PER_GROUP` long, with
/// headings once more than one group shows.
fn command_rows(commands: &[Command], q: &str, l: Lang) -> Vec<Suggestion> {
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
                let completion = format!("/{} ", c.name);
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
                    caret: utf16(&completion),
                    completion,
                }
            })
        })
        .collect()
}

/// Why `draft` cannot go: it starts with `/` and reads as a command (`text::is_command`, so not
/// a path like `/Users/…`), but its name is none of `commands`. Without a list nothing is checked.
fn blocked(commands: &[Command], draft: &str, l: Lang) -> Option<String> {
    let name = draft.strip_prefix('/')?.split_whitespace().next()?;
    if commands.is_empty() || !janus_base::text::is_command(draft) || commands.iter().any(|c| c.name == name) {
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
