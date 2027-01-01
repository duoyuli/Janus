//! What the person does to a record, a goal run or a Solo (`POST /api/{runs,solos}/{id}/actions`):
//! the request and its action, what it came to and why one is refused. An action on one of the
//! record's sessions (`SessionAction`, in `session`) is done the same way for both; the rest is
//! each holder's own (`Runs::action` for a run, `Solos::solo_action` for a Solo). Taking a message
//! back is in `retract`, giving a run or a chat its title in `rename`.

mod rename;
mod request;
pub mod retract;
pub mod session;
pub mod store;
pub use session::{Reply, Said};

use crate::{ControlVia, InputAction, OnWaiting};
use axum::http::StatusCode;
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_kernel::http::ApiError;
use janus_library::artifacts::comments::Carried;
use janus_model::dispatch::{Passed, Stopper};
use janus_model::record::Actor;
use janus_model::record::ops::{self, RecordOp};
use janus_model::who::Team;
use serde::Deserialize;
use serde_json::Value;

/// A person's request to act on a record: the action, and the optional `commandId` and
/// `expectedSequence` that make it safe to send twice.
#[derive(Deserialize, Debug, Clone)]
pub struct ActionRequest {
    #[serde(rename = "commandId", default)]
    pub command_id: Option<String>,
    #[serde(rename = "expectedSequence", default)]
    pub expected_sequence: Option<i64>,
    #[serde(flatten)]
    pub action: RecordAction,
}

janus_base::wire_enum! {
    /// Who a message or an answer to a session is from, as Janus knows it; a request never says. The
    /// person's own are recorded without it, the others by name (`data.by`): only what the person
    /// said in the conversation themselves is their word.
    #[derive(Default)]
    pub enum By {
        /// The person, in the conversation.
        #[default]
        Person = "person",
        /// Their steward, passing on what they told it.
        Steward = "steward",
        /// A page the session published: the comments and forms the person left on it.
        Page = "page",
        /// The chat whose digital employee dispatched this record: what it adds, asks for or answers.
        /// Not the person's word, though it may approve what the work it handed out asks.
        Chat = "chat",
        /// The Loop that dispatched this record: not the person's word either.
        Loop = "loop",
        /// The run's lead, to one of its collaborators.
        Lead = "lead",
    }
}

impl By {
    /// Put on record in `data` who it is from, unless it is the person.
    pub(crate) fn mark(self, data: &mut Value) {
        if self != By::Person {
            data["by"] = Value::from(self.as_str());
        }
    }

    /// Whose event it is: everything read as the person's goes by `Actor::User`, so what a chat's agent
    /// or a Loop says is never theirs.
    pub(crate) fn actor(self) -> Actor {
        match self {
            By::Person | By::Steward | By::Page => Actor::User,
            By::Chat | By::Loop => Actor::Janus,
            By::Lead => Actor::Lead,
        }
    }

    /// Whether it is an agent that said it: whoever handed out the work, not the person.
    pub fn agent(self) -> bool {
        matches!(self, By::Chat | By::Loop | By::Lead)
    }

    /// Whether an agent said it, as the data of its event has it: an answer or a decision of whoever
    /// had the request first.
    pub fn agent_said(d: &Value) -> bool {
        d["by"].as_str().and_then(By::parse).is_some_and(By::agent)
    }

    /// Whether the chat that dispatched the record said it, as the data of its event has it.
    pub fn chat_said(d: &Value) -> bool {
        d["by"] == By::Chat.as_str()
    }

    /// Whether the steward said it for the person, as the data of its event has it.
    pub fn steward_said(d: &Value) -> bool {
        d["by"] == By::Steward.as_str()
    }

    /// Whether it came from a page the session published, as the data of its event has it.
    pub fn page_said(d: &Value) -> bool {
        d["by"] == By::Page.as_str()
    }

    /// Whether the Loop that dispatched the record said it, as the data of its event has it.
    pub fn loop_said(d: &Value) -> bool {
        d["by"] == By::Loop.as_str()
    }

    /// Whether the person said it themselves in the conversation, as its event has it.
    pub fn person_said(e: &janus_model::record::log::Event) -> bool {
        e.actor() == Actor::User && e.data.as_ref().is_some_and(|d| d["by"].is_null())
    }
}

/// What a person can do to a record, by `type`.
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RecordAction {
    /// Answer a question a subtask's agent, or the lead (`ask`, no subtask), is waiting on.
    Answer {
        key: String,
        #[serde(default)]
        subtask: String,
        #[serde(default)]
        answer: String,
        #[serde(default)]
        note: String,
        /// Who it is from: Janus says, a request never does.
        #[serde(skip)]
        by: By,
    },
    /// A message for a session: a member's (`member`) or a subtask's (`subtask`).
    Message {
        #[serde(default)]
        text: String,
        #[serde(default)]
        images: Vec<Value>,
        #[serde(flatten)]
        to: SessionTarget,
        /// Who it is from: Janus says, a request never does.
        #[serde(skip)]
        by: By,
        /// What `text` passes on for the person, from their steward.
        #[serde(skip)]
        passed: Option<Passed>,
        /// The comments on an artifact's page it carries.
        #[serde(skip)]
        comments: Option<Carried>,
    },
    /// A new goal for a goal run's lead, which it works toward from its next turn (`/goal`).
    Goal {
        #[serde(default)]
        text: String,
    },
    Pause,
    Resume,
    /// Start a queued run now, without waiting for a slot.
    Start,
    Cancel {
        /// Who does, when it is not the person there: Janus says, a request never does.
        #[serde(skip)]
        by: Option<Stopper>,
    },
    /// Continue an interrupted, failed or finished record where it was.
    ResumeRun,
    /// The person opened a chat in the app: its session opens if it is closed (`Solos::open_chat`).
    Open,
    /// An Agent is out of quota (`quota.ran_out`): its members go on on Agent `to`, or on the same
    /// one, which has some again; `always` uses `to` from now on without asking.
    Quota {
        key: String,
        #[serde(default)]
        to: Option<String>,
        #[serde(default)]
        always: bool,
    },
    /// The person gives a goal run or a chat its title (`Sessions::rename`).
    Rename {
        #[serde(default)]
        title: String,
    },
    /// Put a temporary chat in project `project` (`Solos::put_in_project`).
    Project {
        project: String,
    },
    /// Bring others into a chat of a project: it goes on as a goal run `team` works on
    /// (`Solos::bring_in`).
    Crew {
        team: Team,
    },
    /// Where the result goes from the next merge-back on (`Runs::set_merge_target`).
    MergeTarget {
        branch: String,
    },
    /// The person takes their message `id`, which waits to go in, out of the queue: to change it in the composer,
    /// or to drop it. Refused once it went in (`Sessions::on_waiting`).
    Unsend {
        id: String,
        #[serde(flatten)]
        to: SessionTarget,
    },
    /// Their waiting message `id` goes in now.
    SendNow {
        id: String,
        #[serde(flatten)]
        to: SessionTarget,
    },
    /// One of the record's sessions, done the same way for a run and a Solo.
    #[serde(untagged)]
    Session(SessionAction),
}

/// What a person does to one session of a record, the same way for a goal run and a Solo
/// (`Sessions::session_action`).
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SessionAction {
    /// Decide an agent's approval request; `option` is the agent's own `optionId`.
    Approve {
        key: String,
        #[serde(default)]
        subtask: String,
        #[serde(default)]
        member: String,
        #[serde(default)]
        allow: bool,
        #[serde(default)]
        option: Option<String>,
        #[serde(default)]
        label: Option<String>,
        /// What the person wants changed in a plan, sent to the agent with the answer.
        #[serde(default)]
        note: String,
        /// Who decides, when it is not the person at the request: Janus says, a request never does.
        #[serde(skip)]
        decided: Decided,
    },
    /// Answer an agent's form.
    Input {
        key: String,
        #[serde(default)]
        subtask: String,
        #[serde(default)]
        member: String,
        action: InputAction,
        #[serde(default)]
        content: Value,
    },
    /// Switch one of an open session's controls.
    Control {
        #[serde(default)]
        id: String,
        #[serde(default)]
        value: Value,
        #[serde(default)]
        via: Option<ControlVia>,
        #[serde(flatten)]
        to: SessionTarget,
    },
    /// Take back the person's newest message to a session (`id`), to edit and send again.
    Retract {
        id: String,
        #[serde(flatten)]
        to: SessionTarget,
    },
    Interrupt {
        #[serde(flatten)]
        to: SessionTarget,
        /// Who does, when it is not the person there: Janus says, a request never does.
        #[serde(skip)]
        by: Option<Stopper>,
    },
    /// Stop one of the commands the session's agent runs in the background, by its id.
    StopBackground {
        id: String,
        #[serde(flatten)]
        to: SessionTarget,
    },
    TakeOver(SessionTarget),
    HandBack(SessionTarget),
    Finish(SessionTarget),
}

/// Who decides an approval, and what they say beyond the option they pick, which goes to the session that
/// asks as a message.
#[derive(Debug, Clone, Default)]
pub struct Decided {
    pub by: By,
    /// Their name, for an agent (`By::agent`).
    pub name: String,
    pub more: String,
}

/// The session an action is for: an agent's open session, or a subtask's.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct SessionTarget {
    #[serde(default)]
    pub member: String,
    #[serde(default)]
    pub subtask: String,
}

impl SessionTarget {
    /// The session it names: a subtask's (with the agent it was sent to, if named), or else an
    /// agent's.
    pub(crate) fn send_to(&self) -> crate::SendTo<'_> {
        use crate::SendTo;
        match self.subtask.as_str() {
            "" => SendTo::Member(&self.member),
            subtask => SendTo::Subtask { subtask, member: Some(self.member.as_str()).filter(|m| !m.is_empty()) },
        }
    }

    /// The conversation it names in the record's view: a subtask's, or else an agent's.
    pub fn conversation(&self) -> (Option<&str>, Option<&str>) {
        if self.subtask.is_empty() { (None, Some(self.member.as_str())) } else { (Some(self.subtask.as_str()), None) }
    }
}

impl RecordAction {
    /// The action on the whole record it is, which the rule of the record's kind answers (`janus_model::record::ops`).
    pub fn op(&self) -> Option<RecordOp> {
        match self {
            RecordAction::Pause => Some(RecordOp::Pause),
            RecordAction::Resume => Some(RecordOp::Resume),
            RecordAction::Start => Some(RecordOp::Start),
            RecordAction::Cancel { .. } => Some(RecordOp::Cancel),
            RecordAction::ResumeRun => Some(RecordOp::ResumeRun),
            RecordAction::Project { .. } => Some(RecordOp::Project),
            RecordAction::Crew { .. } => Some(RecordOp::Crew),
            _ => None,
        }
    }

    /// The request an answer, an approval, a form's reply or an answer about quota settles.
    pub fn request_key(&self) -> Option<&str> {
        match self {
            RecordAction::Answer { key, .. }
            | RecordAction::Quota { key, .. }
            | RecordAction::Session(SessionAction::Approve { key, .. } | SessionAction::Input { key, .. }) => Some(key),
            _ => None,
        }
    }

    /// The waiting message it is about, and what it does to it.
    pub fn on_waiting(&self) -> Option<(OnWaiting, &str, &SessionTarget)> {
        match self {
            RecordAction::Unsend { id, to } => Some((OnWaiting::Unsend, id, to)),
            RecordAction::SendNow { id, to } => Some((OnWaiting::SendNow, id, to)),
            _ => None,
        }
    }

    /// The action's name, as `type` spells it, for messages and the command record.
    pub fn name(&self) -> &'static str {
        match self {
            RecordAction::Answer { .. } => "answer",
            RecordAction::Message { .. } => "message",
            RecordAction::Goal { .. } => "goal",
            RecordAction::Pause => "pause",
            RecordAction::Resume => "resume",
            RecordAction::Start => "start",
            RecordAction::Cancel { .. } => "cancel",
            RecordAction::ResumeRun => "resumeRun",
            RecordAction::Open => "open",
            RecordAction::Quota { .. } => "quota",
            RecordAction::Rename { .. } => "rename",
            RecordAction::MergeTarget { .. } => "mergeTarget",
            RecordAction::Project { .. } => "project",
            RecordAction::Crew { .. } => "crew",
            RecordAction::Unsend { .. } => "unsend",
            RecordAction::SendNow { .. } => "sendNow",
            RecordAction::Session(a) => a.name(),
        }
    }
}

impl SessionAction {
    pub fn name(&self) -> &'static str {
        match self {
            SessionAction::Approve { .. } => "approve",
            SessionAction::Input { .. } => "input",
            SessionAction::Control { .. } => "control",
            SessionAction::Retract { .. } => "retract",
            SessionAction::Interrupt { .. } => "interrupt",
            SessionAction::StopBackground { .. } => "stopBackground",
            SessionAction::TakeOver(_) => "takeOver",
            SessionAction::HandBack(_) => "handBack",
            SessionAction::Finish(_) => "finish",
        }
    }

    /// The subtask whose session it is for; empty outside a subtask.
    pub fn subtask(&self) -> &str {
        match self {
            SessionAction::Approve { subtask, .. } | SessionAction::Input { subtask, .. } => subtask,
            SessionAction::Control { to, .. }
            | SessionAction::Retract { to, .. }
            | SessionAction::Interrupt { to, .. }
            | SessionAction::StopBackground { to, .. }
            | SessionAction::TakeOver(to)
            | SessionAction::HandBack(to)
            | SessionAction::Finish(to) => &to.subtask,
        }
    }
}

/// What a request to act on a record came to.
pub enum ActionReply {
    Done,
    /// A request with a `commandId` whose action already took effect: nothing was done again.
    Duplicate,
    /// An answer to a request somebody already answered or withdrew (on the Mac, by
    /// the steward): nothing was done, and there is nothing left to do.
    Settled(Settled),
}

janus_base::wire_enum! {
    /// How a request the person answers again was settled before.
    pub enum Settled {
        Answered = "answered",
        Withdrawn = "withdrawn",
    }
}

impl Settled {
    /// What the person reads instead of an error.
    pub fn text(self, l: Lang) -> &'static str {
        match self {
            Settled::Answered => l.pick("这个请求已经在别处回答了", "This request was already answered elsewhere"),
            Settled::Withdrawn => {
                l.pick("这个请求已经撤回了，不用再回答", "This request was withdrawn; there is nothing to answer")
            }
        }
    }
}

/// Why a request to act on a record, or to delete it, was turned down.
#[derive(Debug)]
pub enum Refused {
    NotFound,
    /// The record's state does not allow it now (a delete: it is still working; stop it first).
    Conflict(anyhow::Error),
    Invalid(anyhow::Error),
}

impl From<anyhow::Error> for Refused {
    /// A refusal of the action rule keeps its kind: the record's state refuses (409), or the
    /// request does (400).
    fn from(err: anyhow::Error) -> Refused {
        match err.downcast_ref::<ops::Why>() {
            Some(why) if why.conflict() => Refused::Conflict(err),
            _ => Refused::Invalid(err),
        }
    }
}

impl From<ops::Why> for Refused {
    fn from(why: ops::Why) -> Refused {
        anyhow::Error::new(why).into()
    }
}

/// The stored record of run or Solo `id`, or 404: what the record's file, stream and Artifact
/// pages open first.
pub fn stored_record(k: &janus_kernel::Kernel, id: &str) -> Result<janus_kernel::records::RecordRow, ApiError> {
    use janus_kernel::records::RecordsDb;
    k.db.record(id)?.ok_or_else(|| ApiError::from(Refused::NotFound))
}

/// A run that is not there is 404, a state that does not allow the request 409, anything else 400.
impl From<Refused> for ApiError {
    fn from(refused: Refused) -> ApiError {
        match refused {
            Refused::NotFound => ApiError::worded(StatusCode::NOT_FOUND, |l| {
                Problem::refusal(l.pick("任务不存在", "The run does not exist"))
            }),
            Refused::Conflict(err) => ApiError::of(StatusCode::CONFLICT, err),
            Refused::Invalid(err) => err.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing run is 404, a run whose state does not allow the request 409, anything else 400;
    /// the words stay as Janus wrote them, a refusal of the run-action rule in the asked language.
    #[test]
    fn refusals_keep_their_status_and_message() {
        use axum::http::StatusCode;
        use janus_base::lang::Lang;
        let answer = |r: Refused, l: Lang| {
            let e = ApiError::from(r);
            (e.status(), e.problem(l).title)
        };
        assert_eq!(answer(Refused::NotFound, Lang::Zh), (StatusCode::NOT_FOUND, "任务不存在".into()));
        assert_eq!(answer(Refused::NotFound, Lang::En), (StatusCode::NOT_FOUND, "The run does not exist".into()));
        let busy = Refused::Conflict(anyhow::anyhow!("还在进行"));
        assert_eq!(answer(busy, Lang::Zh), (StatusCode::CONFLICT, "还在进行".into()));
        let queued = janus_model::run::ops::GoalWhy::Queued;
        let why = Refused::from(janus_model::record::ops::Why::from(queued.clone()));
        let (status, title) = answer(why, Lang::En);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(title, janus_model::record::ops::Reason::text(&queued, Lang::En));
        let invalid = Refused::Invalid(anyhow::anyhow!("没有这个子任务").context("重试失败"));
        let e = ApiError::from(invalid);
        let p = e.problem(Lang::Zh);
        assert_eq!((e.status(), p.title.as_str()), (StatusCode::BAD_REQUEST, "重试失败"));
        assert!(p.detail.contains("没有这个子任务"));
        assert!(!ApiError::not_found("记忆 n1 不存在").problem(Lang::Zh).fix.is_empty(), "a 404 says what to do");
    }

    /// A target the app sends names a session by type: an agent's, or a subtask's with the agent
    /// it was sent to when the app named one.
    #[test]
    fn a_target_names_its_session_by_type() {
        use crate::SendTo;
        let to = |member: &str, subtask: &str| SessionTarget { member: member.into(), subtask: subtask.into() };
        assert_eq!(to("lead", "").send_to(), SendTo::LEAD);
        assert_eq!(to("", "T1").send_to(), SendTo::Subtask { subtask: "T1", member: None });
        assert_eq!(to("m1", "T1").send_to(), SendTo::Subtask { subtask: "T1", member: Some("m1") });
    }

    /// Every action reads from the one `type` field: one on a whole record or a session's, with
    /// `commandId` beside it.
    #[test]
    fn each_action_is_read_by_its_type() {
        let read = |s: &str| serde_json::from_str::<ActionRequest>(s).unwrap();
        assert!(matches!(read(r#"{"type":"pause"}"#).action, RecordAction::Pause));
        let r = read(r#"{"type":"message","text":"hi","member":"lead","commandId":"c1"}"#);
        assert_eq!(r.command_id.as_deref(), Some("c1"));
        assert!(matches!(r.action, RecordAction::Message { ref to, .. } if to.member == "lead"));
        let r = read(r#"{"type":"approve","key":"k","allow":true,"subtask":"T1"}"#);
        assert_eq!(r.action.request_key(), Some("k"));
        assert!(matches!(r.action, RecordAction::Session(SessionAction::Approve { allow: true, .. })));
        let r = read(r#"{"type":"retract","id":"m1","subtask":"T1"}"#);
        assert!(matches!(&r.action, RecordAction::Session(a) if a.subtask() == "T1" && a.name() == "retract"));
        assert!(matches!(
            read(r#"{"type":"takeOver","member":"lead"}"#).action,
            RecordAction::Session(SessionAction::TakeOver(_))
        ));
        let r = read(r#"{"type":"quota","key":"q1","to":"codex-2","always":true}"#);
        assert!(r.action.request_key() == Some("q1") && r.action.name() == "quota" && r.action.op().is_none());
        assert!(serde_json::from_str::<ActionRequest>(r#"{"type":"quota","to":"codex-2"}"#).is_err());
        // An unknown type, or a session's action without what it needs, is refused.
        assert!(serde_json::from_str::<ActionRequest>(r#"{"type":"nope"}"#).is_err());
        assert!(serde_json::from_str::<ActionRequest>(r#"{"type":"approve"}"#).is_err());
    }
}
