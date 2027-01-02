//! The steward's activity (`steward_activity`, 操作记录): one row for each thing the steward or the person did, its
//! kind in a column and its data as JSON of the kind's own shape. Writers build a `ActivityData`,
//! readers match on it; a row whose data does not fit its kind is an error, as no release wrote
//! one (version 69 dropped those there were).

use crate::wiki::store::Author;
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use janus_model::shown::Destination;
use serde::{Deserialize, Serialize};
use serde_json::Value;

wire_enum! {
    /// What an activity row records; the shape of its data is `ActivityData`'s variant of the same name.
    pub enum ActivityKind {
        Wiki = "wiki",
        Suggested = "suggested",
        FollowUp = "follow_up",
        FollowUpChanged = "follow_up_changed",
        FollowUpClosed = "follow_up_closed",
        Organized = "organized",
        NothingNew = "nothing_new",
        Tried = "tried",
        Checked = "checked",
        Revisited = "revisited",
        Collected = "collected",
        Brief = "brief",
        BriefNothing = "brief_nothing",
        Dispatched = "dispatched",
        Drafted = "drafted",
        Relayed = "relayed",
        Answered = "answered",
        Stopped = "stopped",
        Retried = "retried",
        LoopWoken = "loop_woken",
        TidyLooked = "tidy_looked",
        Tidied = "tidied",
        Used = "used",
        Ran = "ran",
        GaveFile = "gave_file",
        RoutineChanged = "routine_changed",
        RoutineDrafted = "routine_drafted",
    }
}

/// A page of the wiki changed in one commit; undoing it puts the page back as it was before,
/// while nothing changed it since.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WikiLog {
    /// The page's path.
    pub page: String,
    pub commit: String,
    pub author: Author,
    /// What changed, in words.
    pub line: String,
}

/// The steward would change what the person wrote in the wiki, and asks them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuggestedLog {
    pub suggestion: String,
    /// The page's title.
    pub page: String,
    pub text: String,
}

/// The steward noted a follow-up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpLog {
    pub follow_up: String,
    pub text: String,
}

/// The steward changed an open follow-up's words or due time because what it learned changed it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpChangedLog {
    pub follow_up: String,
    /// The words and due time as it made them.
    pub text: String,
    pub due: Option<i64>,
    pub was: FollowUpWas,
    pub why: String,
}

/// A follow-up's words and due time before the steward changed them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowUpWas {
    pub text: String,
    pub due: Option<i64>,
}

/// The steward closed an open follow-up: done, no longer needed or overtaken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpClosedLog {
    pub follow_up: String,
    pub text: String,
    pub why: String,
}

/// A look over what came in woke the agent and went well. The next look reads from `until`;
/// before the first, it goes a month back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganizedLog {
    /// What it read, by when items came in: from `since` until the look began.
    pub since: i64,
    pub until: i64,
    /// How many were new.
    pub count: usize,
}

/// A look over what came in found nothing to look at, so the agent was not woken: the look was
/// made all the same, and the next is an interval after it. Only the newest is kept
/// (`StewardDb::note_nothing`), and where the next look reads from stays `OrganizedLog::until`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NothingNewLog {}

wire_enum! {
    /// What the steward does when it is due, each with a time of its own.
    pub enum Timed {
        Organize = "organize",
        Brief = "brief",
        Revisit = "revisit",
    }
}

/// The steward began something because it was due (`janus_kernel::when::Try`, begun at the row's
/// time): what is due after a restart goes by it, whatever came of it. Only the newest of each is
/// kept (`StewardDb::note_tried`), and the page does not list it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriedLog {
    pub what: Timed,
    pub slot: i64,
    pub made_up: bool,
}

/// When a connector was collected, by a source's own times: the row's time is when Janus last began
/// it because it was due, for `slot`, whatever came of it. What went wrong is not kept, as it can
/// hold what an account answered. One row for each source (`StewardDb::note_check`), gone with its
/// sign-in or the consent, and the page does not list it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckedLog {
    pub source: String,
    pub slot: i64,
    pub made_up: bool,
    /// When it last went well, whoever asked for it.
    pub went: Option<i64>,
}

/// The steward revisited the wiki at night; the row is what says tonight's revisit was done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevisitedLog {
    /// How many of its commits.
    pub changed: usize,
}

/// A collection read a connected account with the model: what it kept as items and what it
/// left, and why (`steward_skips`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollectedLog {
    pub source: String,
    /// The source's name then, for a source deleted since.
    pub name: String,
    pub kept: usize,
    pub skipped: usize,
}

/// The steward wrote a brief; the row stays when the person deletes the brief, and it is what
/// says today's brief was written. Its time is when Janus gathered what the brief is of, not when it was
/// written (its message's): the next one begins there, so what came while it was written is not lost.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BriefLog {
    /// The brief's message.
    pub brief: String,
    /// How many items each source took in since the brief before.
    pub collected: Vec<SourceCount>,
}

/// A brief's time came and there was nothing new to write (`Gathered::is_news`), so the agent was not asked:
/// the day is done all the same. Only the newest is kept (`StewardDb::note_nothing`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BriefNothingLog {}

/// How many items one source took in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceCount {
    pub source: String,
    /// Its name then, for a source deleted since.
    pub name: String,
    pub count: usize,
}

/// Who a dispatch went to and where, by name as it was then (`to`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "snake_case")]
pub enum PassedTo {
    /// The hub of a project, who has others do it.
    ProjectHub { project: String },
    /// A team in a project.
    Team { project: String, team: String },
    /// A chat with an Agent, or with a digital employee a follow-up was passed to; in no project it is a
    /// temporary one.
    Chat { with: String, project: Option<String> },
}

impl PassedTo {
    /// Whom it is with, as a sentence names them: 「Site 的项目主控」, 「和 Codex 的临时对话」.
    pub fn words(&self, l: Lang) -> String {
        match self {
            PassedTo::ProjectHub { project } => {
                tr!(l, "「{project}」项目的主控", "the hub of the {project} project")
            }
            PassedTo::Team { project, team } if team.is_empty() => {
                tr!(l, "「{project}」项目", "the {project} project")
            }
            PassedTo::Team { project, team } => {
                tr!(l, "「{project}」项目的团队「{team}」", "the team {team} in the {project} project")
            }
            PassedTo::Chat { with, project: Some(project) } => {
                tr!(l, "「{project}」项目里和 {with} 的对话", "the chat with {with} in the {project} project")
            }
            PassedTo::Chat { with, project: None } => {
                tr!(l, "和 {with} 的临时对话", "the temporary chat with {with}")
            }
        }
    }

    /// Where it goes, told apart at a glance: to the project hub, straight to whom the person named, or to
    /// a temporary chat.
    pub fn goes(&self, l: Lang) -> String {
        let to = match self {
            PassedTo::ProjectHub { project } => Destination::ProjectHub { project },
            PassedTo::Team { project, team } => Destination::Named { project, who: team, team: true },
            PassedTo::Chat { with, project: Some(project) } => Destination::Named { project, who: with, team: false },
            PassedTo::Chat { with, project: None } => Destination::Temporary { who: with },
        };
        to.text(l)
    }

    /// The same for the model, after the id: where it is done, then who does it and what they are.
    pub fn place(&self, l: Lang) -> String {
        match self {
            PassedTo::ProjectHub { project } => {
                tr!(l, "在项目「{project}」，交给主控", "in the project {project}, to its hub")
            }
            PassedTo::Team { project, team } => {
                tr!(l, "在项目「{project}」，交给团队「{team}」", "in the project {project}, to the team {team}")
            }
            PassedTo::Chat { with, project: Some(project) } => {
                tr!(l, "在项目「{project}」，直接交给 {with}", "in the project {project}, straight to {with}")
            }
            PassedTo::Chat { with, project: None } => {
                tr!(l, "临时对话，交给 {with}", "a temporary chat, to {with}")
            }
        }
    }
}

/// A goal went to a team, or a chat started with it; undoing it stops the team's run, while it is
/// not delivered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DispatchedLog {
    #[serde(flatten)]
    pub from: DispatchedFrom,
    pub run: String,
    #[serde(flatten)]
    pub to: PassedTo,
    pub goal: String,
}

/// Where a goal that went to a team or a chat came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DispatchedFrom {
    /// The steward wrote it from the person's message.
    #[serde(rename = "dispatch")]
    Dispatch(String),
    /// The person passed a follow-up on.
    #[serde(rename = "followUp")]
    FollowUp(String),
}

/// The steward wrote a goal for a team or a chat, to go once the person says so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftedLog {
    pub dispatch: String,
    #[serde(flatten)]
    pub to: PassedTo,
    pub goal: String,
    /// The draft's number, the N of 「派N」.
    pub code: i64,
}

/// The steward passed the person's words on to a team's lead, or into a chat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RelayedLog {
    pub run: String,
    #[serde(flatten)]
    pub to: PassedTo,
    pub text: String,
}

/// The steward answered a team's or a chat's question with the person's words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnsweredLog {
    pub run: String,
    #[serde(flatten)]
    pub to: PassedTo,
    /// The question's number in the conversation.
    pub n: i64,
    pub answer: String,
}

/// The steward stopped a team's run, or what it did since its delivery, or a chat's turn, the person asked
/// it to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoppedLog {
    pub run: String,
    #[serde(flatten)]
    pub to: PassedTo,
    /// Why, when the steward said.
    pub reason: Option<String>,
    /// A run delivered before: only what it did since stopped, and what it delivered stands.
    pub rework: bool,
}

/// The steward had a team's run that failed or stopped half way go on from where it was, as the
/// person asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetriedLog {
    pub run: String,
    #[serde(flatten)]
    pub to: PassedTo,
}

/// The steward woke a project's Loop now, as the person asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoopWokenLog {
    #[serde(rename = "loop")]
    pub loop_id: String,
    /// The Loop's name then.
    pub name: String,
    /// Its project's name then.
    pub project: String,
}

/// The steward looked at a folder to tidy it: the plan it proposed, or none when nothing needed
/// tidying. The newest says when the folder is due again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidyLookedLog {
    pub source: String,
    /// The folder's name then, for a source deleted since.
    pub name: String,
    pub plan: Option<String>,
    /// How many changes the plan holds; 0 without one.
    pub count: usize,
}

/// The person ran a plan, and Janus made what of it still held; undoing it puts back what it did,
/// newest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidiedLog {
    pub plan: String,
    pub source: String,
    /// The folder it ran on: undone only while the source still reads it.
    pub path: String,
    pub title: String,
    pub done: Vec<TidyDone>,
    /// What was left alone, and why, in words.
    pub skipped: Vec<String>,
}

/// One change that was made, and where a file moved to the Trash went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TidyDone {
    #[serde(flatten)]
    pub op: super::tidy::TidyOp,
    /// Where the Trash put it (an absolute path); none for the other changes.
    pub trashed: Option<String>,
}

/// The conversation's agent ran tools of the library's MCP servers (`agent::library`), each as
/// soon as it called it: noted here as it begins and again as it ends; nothing of it can be undone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsedLog {
    /// Each tool it ran, in the order first run.
    pub tools: Vec<UsedTool>,
    /// They ran from a script (`run_code`).
    pub code: bool,
}

/// One tool of a library MCP server, how many times one call of the agent's ran it, and how many
/// of those failed or have no result on record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsedTool {
    pub server: String,
    /// The tool's own name on its server.
    pub tool: String,
    pub count: usize,
    pub failed: usize,
    /// Begun and not ended: under way, or Janus stopped meanwhile. Written only then.
    #[serde(default, skip_serializing_if = "is_none")]
    pub open: usize,
}

fn is_none(n: &usize) -> bool {
    *n == 0
}

/// The conversation's agent ran a shell command as the person (`agent::shell`), as soon as it
/// called it: noted here before it starts and again as it ends, without its output; nothing of it can
/// be undone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RanLog {
    /// The command, clipped (`agent::shell::COMMAND_KEPT`).
    pub command: String,
    /// None on record while it runs, and after when Janus stopped before it ended.
    #[serde(flatten)]
    pub end: Option<RanEnd>,
    /// How long it ran; 0 with no end on record.
    pub ms: i64,
}

/// A file went to the person in a chat channel, where they had asked for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GaveFileLog {
    pub name: String,
    /// Where it is on this computer; none for an artifact.
    pub path: Option<String>,
    pub channel: super::channels::ChannelKind,
}

/// How a shell command ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum RanEnd {
    /// It exited by itself with `code`.
    Exited { code: i32 },
    /// A signal from outside Janus ended it.
    Signaled,
    /// It ran past its time and Janus ended it.
    TimedOut,
    /// The conversation ended, and Janus ended it.
    Stopped,
}

/// The steward paused, resumed or deleted a routine, as the person asked in the conversation; undoing
/// it puts the routine back as it stood, while nothing changed that since.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutineChangedLog {
    pub routine: i64,
    /// The routine's name then.
    pub name: String,
    pub from: super::routines::RoutineState,
    pub to: super::routines::RoutineState,
}

/// A routine wrote a draft; the draft is in its history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutineDraftedLog {
    pub routine: i64,
    /// The routine's name then.
    pub name: String,
}

/// Declare `ActivityData` with one variant for each `ActivityKind`, of the same name, and the way between
/// a variant and the row's kind and JSON.
macro_rules! activity_data {
    ($($kind:ident($shape:ty)),+ $(,)?) => {
        /// What an activity row records, in its kind's shape: what the view writes it with and what
        /// undoing it needs.
        #[derive(Clone, Debug, PartialEq)]
        pub enum ActivityData {
            $($kind($shape)),+
        }

        impl ActivityData {
            pub fn kind(&self) -> ActivityKind {
                match self {
                    $(ActivityData::$kind(_) => ActivityKind::$kind),+
                }
            }

            fn to_json(&self) -> serde_json::Result<Value> {
                match self {
                    $(ActivityData::$kind(d) => serde_json::to_value(d)),+
                }
            }

            fn of_json(kind: ActivityKind, data: Value) -> serde_json::Result<ActivityData> {
                Ok(match kind {
                    $(ActivityKind::$kind => ActivityData::$kind(serde_json::from_value(data)?)),+
                })
            }
        }
    };
}

activity_data! {
    Wiki(WikiLog),
    Suggested(SuggestedLog),
    FollowUp(FollowUpLog),
    FollowUpChanged(FollowUpChangedLog),
    FollowUpClosed(FollowUpClosedLog),
    Organized(OrganizedLog),
    NothingNew(NothingNewLog),
    Tried(TriedLog),
    Checked(CheckedLog),
    Revisited(RevisitedLog),
    Collected(CollectedLog),
    Brief(BriefLog),
    BriefNothing(BriefNothingLog),
    Dispatched(DispatchedLog),
    Drafted(DraftedLog),
    Relayed(RelayedLog),
    Answered(AnsweredLog),
    Stopped(StoppedLog),
    Retried(RetriedLog),
    LoopWoken(LoopWokenLog),
    TidyLooked(TidyLookedLog),
    Tidied(TidiedLog),
    Used(UsedLog),
    Ran(RanLog),
    GaveFile(GaveFileLog),
    RoutineChanged(RoutineChangedLog),
    RoutineDrafted(RoutineDraftedLog),
}

/// One row of the activity.
#[derive(Clone, Debug)]
pub struct Activity {
    pub id: String,
    /// The message it is shown under: the one whose wake did it; none for what no message asked
    /// for. Stored in the data, as `by`.
    pub by: Option<String>,
    pub data: ActivityData,
    pub at: i64,
    pub undone_at: Option<i64>,
}

impl Activity {
    /// A new entry, done at `at`.
    pub fn new(data: ActivityData, by: Option<String>, at: i64) -> Activity {
        Activity { id: janus_base::util::new_id("l"), by, data, at, undone_at: None }
    }

    pub fn kind(&self) -> ActivityKind {
        self.data.kind()
    }

    /// The row's `data`: the kind's shape, with `by` when there is one.
    pub(crate) fn stored(&self) -> serde_json::Result<String> {
        let mut data = self.data.to_json()?;
        if let (Some(by), Value::Object(o)) = (&self.by, &mut data) {
            o.insert("by".into(), Value::String(by.clone()));
        }
        Ok(data.to_string())
    }
}

/// A activity row (`id, kind, data, at, undone_at`).
pub(crate) fn activity_of(r: &rusqlite::Row) -> rusqlite::Result<Activity> {
    let kind: String = r.get(1)?;
    let data: String = r.get(2)?;
    let bad = |i: usize, e: Box<dyn std::error::Error + Send + Sync>| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e)
    };
    let kind = ActivityKind::parse(&kind).ok_or_else(|| bad(1, format!("log kind {kind}").into()))?;
    let (by, data) = parsed(kind, &data).map_err(|e| bad(2, e.into()))?;
    Ok(Activity { id: r.get(0)?, by, data, at: r.get(3)?, undone_at: r.get(4)? })
}

/// A row's `data` as the shape of `kind`, and its `by`.
fn parsed(kind: ActivityKind, data: &str) -> serde_json::Result<(Option<String>, ActivityData)> {
    let mut data: Value = serde_json::from_str(data)?;
    let by = match data.as_object_mut().and_then(|o| o.remove("by")) {
        Some(by) => serde_json::from_value(by)?,
        None => None,
    };
    Ok((by, ActivityData::of_json(kind, data)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind's data is stored as the JSON its readers before typing read, `by` beside it.
    #[test]
    fn data_keeps_its_stored_shape() {
        let cases = [
            (
                ActivityData::Wiki(WikiLog {
                    page: "人/张三".into(),
                    commit: "abc".into(),
                    author: Author::Relayed,
                    line: "加了一句".into(),
                }),
                r#"{"author":"relayed@janus.local","by":"m1","commit":"abc","line":"加了一句","page":"人/张三"}"#,
            ),
            (
                ActivityData::FollowUpChanged(FollowUpChangedLog {
                    follow_up: "t1".into(),
                    text: "b".into(),
                    due: None,
                    was: FollowUpWas { text: "a".into(), due: Some(5) },
                    why: "w".into(),
                }),
                r#"{"by":"m1","due":null,"followUp":"t1","text":"b","was":{"due":5,"text":"a"},"why":"w"}"#,
            ),
            (
                ActivityData::Dispatched(DispatchedLog {
                    from: DispatchedFrom::FollowUp("t1".into()),
                    run: "r".into(),
                    to: PassedTo::Team { project: "T".into(), team: "Crew".into() },
                    goal: "g".into(),
                }),
                r#"{"by":"m1","followUp":"t1","goal":"g","project":"T","run":"r","team":"Crew","to":"team"}"#,
            ),
            (
                ActivityData::Dispatched(DispatchedLog {
                    from: DispatchedFrom::Dispatch("d1".into()),
                    run: "r2".into(),
                    to: PassedTo::Chat { with: "Claude Code".into(), project: None },
                    goal: "g".into(),
                }),
                r#"{"by":"m1","dispatch":"d1","goal":"g","project":null,"run":"r2","to":"chat","with":"Claude Code"}"#,
            ),
            (
                ActivityData::Brief(BriefLog {
                    brief: "b1".into(),
                    collected: vec![SourceCount { source: "s".into(), name: "文件夹".into(), count: 2 }],
                }),
                r#"{"brief":"b1","by":"m1","collected":[{"count":2,"name":"文件夹","source":"s"}]}"#,
            ),
        ];
        for (data, json) in cases {
            let e = Activity::new(data.clone(), Some("m1".into()), 0);
            let stored: Value = serde_json::from_str(&e.stored().unwrap()).unwrap();
            assert_eq!(stored, serde_json::from_str::<Value>(json).unwrap());
            assert_eq!(parsed(data.kind(), json).unwrap(), (Some("m1".into()), data));
        }
        let gone = Activity::new(
            ActivityData::Stopped(StoppedLog {
                run: "r".into(),
                to: PassedTo::ProjectHub { project: "T".into() },
                reason: Some("w".into()),
                rework: false,
            }),
            None,
            0,
        );
        assert_eq!(
            serde_json::from_str::<Value>(&gone.stored().unwrap()).unwrap(),
            serde_json::json!({ "run": "r", "to": "project_hub", "project": "T", "reason": "w", "rework": false })
        );
    }

    /// Data that does not fit its kind is not read as something else.
    #[test]
    fn data_that_does_not_fit_its_kind_is_an_error() {
        assert!(parsed(ActivityKind::Organized, r#"{"since":1,"until":2}"#).is_err());
        assert!(parsed(ActivityKind::Dispatched, r#"{"run":"r","to":"team","project":"T","goal":"g"}"#).is_err());
        assert!(parsed(ActivityKind::Stopped, r#"{"run":"r","project":"T"}"#).is_err());
        assert!(
            parsed(ActivityKind::Wiki, r#"{"page":"p","commit":"c","author":"assistant@janus.local","line":"l"}"#)
                .is_err()
        );
        assert!(parsed(ActivityKind::Brief, "null").is_err());
    }
}
