//! The ports between Janus's parts: what a part asks of a part beside it, as a trait that names
//! only the types of the packages below (the session layer and under it), never a part's own. The
//! part that knows the answer implements it, and the service hands the implementation to the part
//! that asks where it puts them together, so neither depends on the other
//! (docs/decisions/20261223-code_structure.md#ports).
//!
//! A port says which way a call goes, not what kinds there are: a closed set (the kinds of a
//! record, of an agent) is still one `match` listing each.

use anyhow::Result;
use janus_agents::usage::Ledger;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_base::problem::Problem;
use janus_kernel::records::RecordRow;
use janus_model::chat::NewChat;
use janus_model::dispatch::{HandedBack, HandedTo, Stopper};
use janus_model::inbox::{InboxLists, RecordEntries};
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::pending::{LoggedPause, RecordAsks};
use janus_model::record::facts::OpFacts;
use janus_model::record::glance::RecordGlance;
use janus_model::record::status::{CutOff, RunOrigin};
use janus_model::run::glance::GoalGlance;
use janus_model::run::merge::MergeBack;
use janus_model::run::origin::NewGoal;
use janus_model::session::SessionKey;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::now::Now;
use janus_model::shown::{Asked, LeftWork};
use janus_model::tools::Tools;
use janus_model::who::Team;
use janus_session::Deleted;
use janus_session::action::{ActionReply, ActionRequest, RecordAction, Refused};
use janus_session::first_asked::Stands;
use janus_session::messages::HandedBy;
use janus_session::serve::Caller;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

/// What a port's `async` method returns: a future the caller awaits, boxed so the port stays a
/// trait object.
pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the other parts ask of goal runs: a Loop and the steward put a goal on a project's queue, a
/// Loop and the project memory's consolidation read what a run delivered. Goal runs answer it.
pub trait GoalRuns: Send + Sync {
    /// Put `goal` on the queue of `project` for `origin`: checked now (the project, its members, their
    /// agents) so whoever asked hears at once, started with a free slot before this returns. The
    /// new run's id.
    fn enqueue(&self, goal: NewGoal) -> Boxed<'_, Result<String>>;

    /// Put `goal` (with its `images`) on the queue of `project` as run `id`, chosen by whoever asked
    /// before it is queued, and hand out free slots in the background: they hear at once that it
    /// is queued, not once it is set up.
    fn enqueue_now(&self, id: &str, goal: NewGoal) -> Result<()>;

    /// Chat `chat` goes on as a goal run `team` works on, under the id and with the log it has: its
    /// session is closed, and nothing opens it meanwhile. It waits on the queue as a new run does.
    /// The caller holds `WorktreeWrites`.
    fn take_chat(&self, chat: &RecordRow, team: &Team) -> Result<()>;

    /// Run `run_id`'s last delivery as one text (`janus_model::run::merge::delivery_text`), with
    /// where the result is now; `None` before it delivered.
    fn last_delivery_text(&self, run_id: &str) -> Option<String>;

    /// Whether the person paused run `run_id` (the service's memory, gone at a restart).
    fn paused(&self, run_id: &str) -> bool;

    /// Every run's merge-backs at or after `since` (ms), oldest first.
    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>>;

    /// Request `key` of run `run_id`, a question or an approval someone had first, waits for the person
    /// from now on, and `why` says so; `false` when it is not with them any more.
    fn question_returned(&self, run_id: &str, key: &str, why: Returned) -> Result<bool>;

    /// `chat` (a chat, or a Loop's session) answers request `key` of run `run_id`, which went to it
    /// first; how it stands then (`Runs::answer_from_chat`).
    fn answer_from_chat<'a>(
        &'a self,
        chat: &'a str,
        run_id: &'a str,
        key: &'a str,
        answer: &'a str,
    ) -> Boxed<'a, Result<Stands>>;

    /// Tell the lead of run `run_id` what whoever dispatched it (`from`) adds
    /// (`Sessions::post_from_dispatcher`): one that ended goes on with it, as with the person's message.
    /// One that waits for its turn reads it as it starts, one that could not start does so now; refused for
    /// one that was stopped.
    fn tell_from_dispatcher<'a>(&'a self, run_id: &'a str, from: HandedBy<'a>, words: &'a str)
    -> Boxed<'a, Result<()>>;

    /// Stop run `run_id` as the person would; one being set up, once it is. `by`: who does, when it is not the
    /// person.
    fn stop<'a>(&'a self, run_id: &'a str, by: Option<&'a Stopper>) -> Boxed<'a, Result<()>>;

    /// The title of the run that changes the repository folder `top` itself, `None` when none does.
    fn run_in_folder(&self, top: &Path) -> Option<String>;
}

/// What goal runs ask of the Solos: which of them is changing files in a folder right now. The Solos
/// answer it.
pub trait FolderWork: Send + Sync {
    /// The title of a chat that is in the middle of a turn in the folder `top` or one inside it, or about
    /// to begin one; `None` when none is.
    fn chat_at_work(&self, top: &Path) -> Option<String>;
}

/// What was said in a chat or a goal run, as an agent that looks at it with `status` reads it. The steward
/// answers it.
pub trait Conversations: Send + Sync {
    /// The outline of record `row`, each entry with its number, or entry `entry` in full with those around
    /// it.
    fn said(&self, row: &RecordRow, entry: Option<i64>, l: Lang) -> Result<String>;
}

/// Who dispatched a record, a chat or a Loop, hears its questions and approvals before the person. The
/// Solos answer it.
pub trait HearsFirst: Send + Sync {
    /// Who hears the requests of `record` first, when one dispatched it and can answer now: it is not
    /// stopped or paused, its Agent has quota, and the person has not taken the record over.
    fn first_asked(&self, record: &str) -> Option<FirstAsked>;

    /// Request `key` of `record` is on record as theirs to answer: they are told in the background. One
    /// they cannot be told, or do not answer, comes back to the person.
    fn ask(&self, record: &str, key: &str);

    /// The person answered request `key` of `record` themselves: whoever it was put to is told, with what
    /// they read next.
    fn answered(&self, record: &str, key: &str);
}

/// What the other parts ask of the project memory: goal runs, what a session that may write it is
/// told of it and its tools on that session's `janus` server; the steward, what a consolidation
/// kept of the person's corrections. The project memory answers it.
pub trait ProjectMemory: Send + Sync {
    /// The part of a session's system layer about project `project`'s memory, in `l`, for a session
    /// that may write it: how many memories earlier runs kept, and how to weigh them.
    fn note(&self, project: &str, l: Lang) -> String;

    /// The memory tools a session with `tools` has, described in `l`.
    fn tool_definitions(&self, tools: Tools, l: Lang) -> Vec<Value>;

    /// Memory tool `name` called by the session in `seat` of `c`, which has `tools`; its error
    /// is the text the agent reads. `None` when `name` is no memory tool.
    fn tool(
        &self,
        c: &dyn Caller,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>>;

    /// What consolidation `id` kept of the person's corrections: the preferences and ways of
    /// working it wrote or rewrote, and what the person said in the runs it was told of. `None`
    /// unless it was delivered, is not undone, its project is still there and it kept such a memory.
    fn corrections(&self, id: &str) -> Result<Option<Corrections>>;
}

/// What holding asks of the project memory when a project is deleted: how much there is, and to
/// forget it all. The project memory answers it.
pub trait KeptMemories: Send + Sync {
    /// How many memories project `project` keeps.
    fn count(&self, project: &str) -> Result<usize>;

    /// Forget every memory of `project`, their earlier versions too.
    fn forget(&self, project: &str) -> Result<()>;
}

/// What the steward asks of the Solos: start a chat, see the projects' Loops, wake one. The Solo
/// kinds (chats, Loops) answer it.
pub trait SoloStarts: Send + Sync {
    /// Start chat `c` for `origin`, the person or the steward; its id. With an Agent itself, the
    /// chat has the model, effort and controls the person last chatted with it in, under the ones
    /// picked for it.
    fn start_chat(&self, c: NewChat, origin: RunOrigin) -> Result<String>;

    /// Outside a Git repository work is done in the folder itself, so one piece at a time: what someone
    /// else handed out in `project`, but `but`, that may still change its folder, as its title and id.
    /// `None` when there is none, or in a repository, where each has a copy.
    fn folder_taken(&self, project: &str, but: &str) -> Result<Option<String>>;

    /// What chat or Loop's session `place` handed out that goes on when that itself is stopped, each as its
    /// title and id; what the person took over is theirs and not listed.
    fn still_out(&self, place: &str) -> Result<Vec<String>>;

    /// Every project's Loops, each with whether it is awake now.
    fn loops(&self) -> Result<Vec<LoopGlance>>;

    /// Wake Loop `id` now, as when the person wakes it; an error when there is no such Loop.
    fn wake_loop_now(&self, id: &str) -> Result<()>;

    /// The lists are read: what the chats' copies have that the person's branches do not may have changed
    /// since (merged in a terminal). Looked at in the background, and the lists hear of it.
    fn lists_read(&self);

    /// Tell chat `chat` what came of work it dispatched: `back` for the person who reads the chat,
    /// `words` in its language for its agent. In a turn it reads it once that is over, with whatever
    /// else came back meanwhile; a closed one opens again.
    fn hand_back<'a>(
        &'a self,
        chat: &'a str,
        back: &'a HandedBack,
        words: &'a (dyn Fn(Lang) -> String + Sync),
    ) -> Boxed<'a, Result<HandedTo>>;

    /// The Loop whose session Solo `solo` is; `None` for any other record.
    fn loop_of(&self, solo: &str) -> Option<LoopGlance>;

    /// Why no Loop can work now and what the person can do about it, in `l`; `None` while they can.
    fn loops_stopped(&self, l: Lang) -> Option<Problem>;
}

/// What holding asks of a kind of record whose sessions are held in memory: goal runs and the
/// Solos each answer it for their own records, and holding picks one by the record's owner
/// (`LogOwner`), so it serves the person's lists, actions and deletions without naming either.
pub trait Holds: Send + Sync {
    /// Whether record `id` is in memory now.
    fn live(&self, id: &str) -> bool;

    /// How record `id`'s open sessions are now; none when it is not in memory.
    fn now(&self, id: &str) -> Option<Vec<Now>>;

    /// What the action rule of its kind reads about record `row`: the memory of it when it is
    /// live, its record otherwise.
    fn facts(&self, row: &RecordRow) -> OpFacts;

    /// Do the person's `action` on record `row`, once the session layer has checked the request.
    fn act<'a>(&'a self, row: &'a RecordRow, action: &'a RecordAction) -> Boxed<'a, std::result::Result<(), Refused>>;

    /// Delete record `id` and everything Janus kept for it, as the person asked; what to tell
    /// them of what stayed.
    fn delete<'a>(&'a self, id: &'a str) -> Boxed<'a, std::result::Result<Deleted, Refused>>;

    /// Delete record `id` because its project is deleted: like `delete`, but what still works is
    /// stopped first instead of refused.
    fn discard<'a>(&'a self, id: &'a str) -> Boxed<'a, std::result::Result<Deleted, Refused>>;

    /// Whether record `row` has a result that is not on the person's branch yet, which deleting it
    /// only keeps as a patch. Runs git.
    fn unmerged(&self, row: &RecordRow) -> bool;

    /// The idlest main session that could close to free a seat: since when it is idle (ms) and
    /// whose it is.
    fn idlest(&self) -> Option<(i64, String)>;

    /// Ask record `id`'s main session to close and give its seat back.
    fn park(&self, id: &str);

    /// The records whose agents are at work now, which restarting the server would cut off.
    fn at_work(&self) -> Vec<String>;

    /// What of them the person is asked about before quitting cuts it off.
    fn quit_cuts_off(&self) -> Option<CutOff> {
        (!self.at_work().is_empty()).then_some(CutOff::Work)
    }

    /// Whether a record in memory holds agent `agent`: works with it or keeps a session of it
    /// open.
    fn holds_agent(&self, agent: &str) -> bool;
}

/// What the steward and a record's pages ask of the records the person works with: whether one
/// is in memory and what can be done to it, what it asks of the person now, its state in a word or
/// two, how the lists show it, the inbox, and an action on it as a button on its page takes it.
/// Where goal runs and Solos meet (`Holding`) answers it.
pub trait Records: Send + Sync {
    /// Whether record `id` is in memory now, a goal run or a Solo: its page offers to work it.
    fn live(&self, id: &str) -> bool;

    /// The open sessions of record `id` as they are now, beside what its log says of them.
    fn now(&self, id: &str) -> Vec<Now>;

    /// What the action rule of its kind reads about the record `row` records.
    fn facts(&self, row: &RecordRow) -> OpFacts;

    /// What record `row` asks of the person now, worded in `l`, as the inbox reads it.
    fn asks(&self, row: &RecordRow, l: Lang) -> Result<RecordAsks>;

    /// Record `row`'s state in a word or two, as its row in the lists shows it.
    fn row_label(&self, row: &RecordRow, l: Lang) -> Pill;

    /// `rows` as the run lists show them, written in `l`.
    fn listed(&self, rows: Vec<RecordRow>, l: Lang) -> Result<Vec<RecordGlance>>;

    /// The inbox's open entries in `l`, put off or not as of `now` (ms).
    fn inbox(&self, l: Lang, now: i64) -> Result<InboxLists>;

    /// Act on record `id` as the person would from its page: the same checks, the same reply.
    fn request_action<'a>(
        &'a self,
        id: &'a str,
        req: &'a ActionRequest,
    ) -> Boxed<'a, std::result::Result<ActionReply, Refused>>;
}

/// What the steward's conversation shows of the records it tells of, drawn as a chat's page draws those it
/// handed out. The pages answer it.
pub trait WorkShown: Send + Sync {
    /// Each of `work` as its card in `l`, in their order, the words with it saying where it went.
    fn work(&self, work: &[(RecordRow, String)], l: Lang) -> Result<Vec<Value>>;

    /// How each of `rows` stands in a word or two, in their order, as its card says.
    fn states(&self, rows: &[&RecordRow], l: Lang) -> Result<Vec<Pill>>;

    /// What chat `row` had handed out by `until` (ms) that goes on now, for the person to
    /// stop one by one; none they took over.
    fn left_going(&self, row: &RecordRow, until: i64, l: Lang) -> Result<Vec<LeftWork>>;

    /// The requests `asks` as cards in `l`, those still on record.
    fn asked(&self, asks: &[AskNumber], l: Lang) -> Result<AsksShown>;
}

/// A request by the number it has where it is shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AskNumber {
    /// The record that asks, and the request's key there.
    pub record: String,
    pub key: String,
    pub n: i64,
}

/// Requests as cards (`WorkShown::asked`).
#[derive(Default)]
pub struct AsksShown {
    /// Each request's, by its number.
    pub asked: HashMap<i64, Asked>,
    /// Who asks each, as their tile shows them, by the same.
    pub faces: HashMap<i64, Value>,
    /// What the person answers those that wait for them with, as a chat's page has them for the work it
    /// handed out (`cards`).
    pub cards: Vec<Value>,
}

/// What the other parts read off a record's view: where a goal run is (the steward), who has a
/// record paused (goal runs at a restart, a Loop over the runs it dispatched), what a run used
/// (goal runs, for the lead), and what a record asks of the person (the inbox). The view answers
/// it, from the fold it keeps of each record's log.
pub trait RecordViews: Send + Sync {
    /// Goal run `id` at a glance, in `l`; `None` when there is no such run.
    fn goal_glance(&self, id: &str, l: Lang) -> Result<Option<GoalGlance>>;

    /// Who has record `id` paused as its log replays it; `None` while it is not paused.
    fn pause(&self, id: &str) -> Result<Option<LoggedPause>>;

    /// Run `id`'s usage ledger up to and including seq `until` (all of it without); `None` when
    /// there is no such run.
    fn usage_ledger(&self, id: &str, until: Option<i64>) -> Result<Option<Ledger>>;

    /// What record `row` asks of the person now, worded in `l`; `live` when it is in memory.
    fn asks(&self, row: &RecordRow, live: bool, l: Lang) -> Result<RecordAsks>;

    /// Record `row`'s part of the inbox in `l`, under its project's name `project_name`; `live` when
    /// it is in memory.
    fn inbox_entries(&self, row: &RecordRow, project_name: String, live: bool, l: Lang) -> Result<RecordEntries>;

    /// Forget the folds of the records `keep` does not name, but for the few last asked about:
    /// the inbox keeps the ones it reads.
    fn keep_only(&self, keep: &HashSet<String>);
}
