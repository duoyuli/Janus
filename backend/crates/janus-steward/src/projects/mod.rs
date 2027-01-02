//! The steward sees every project of the person's, their runs and chats, and hands the person's work
//! on, with the four tools several roles hold (`janus_model::tools::common`): `dispatch`, `send`, `status`
//! and `stop`. Work goes to a project's 项目主控, who finds out what is meant and has others do it; to
//! the Agent or the team the person named, straight; or with no project to an Agent, in a directory of
//! its own (`Steward::goes_to`). Only the conversation's agent hands work off (`Job::may_use`), and what
//! it writes is a draft that goes once the person says so, one for each message, project and whom it
//! goes to: the go is the app's button or the person's own words (「派3」), which Janus reads before the
//! model wakes; the model has no tool for it. The person turns on, for each project, that work there
//! goes at once, with no draft (`Settings::auto_dispatch`); nothing the model says does. The goal
//! carries the person's words as they were, copied by Janus, apart from what the steward wrote. On a
//! project's goal run, or a chat it started, it may, as the person says this turn, pass their words on
//! or stop it (`runs`).

pub(crate) mod messages;

mod approval;
mod chats;
mod drafts;
mod handed;
mod lately;
#[cfg(test)]
mod look_tests;
mod one_project;
mod overview;
mod prompt;
mod runs;
mod status;
mod view;
mod who;

pub use drafts::DraftSend;
pub(crate) use drafts::{fitting, to_drafts};
pub(crate) use prompt::definitions;

use crate::Settings;
use crate::Steward;
use crate::agent::tools::{Tool, log, log_by};
use crate::agent::work::Wake;
use crate::store::activity::{
    ActivityData, AnsweredLog, DispatchedFrom, DispatchedLog, DraftedLog, LoopWokenLog, PassedTo, RelayedLog,
    RetriedLog, StoppedLog,
};
use crate::store::channels::Delivery;
use crate::store::projects::{Asked, Dispatch, DispatchState, DispatchTarget, DispatchTo, Said};
use crate::store::{Message, MessageKind, Via};
use anyhow::{Context, Result, anyhow, bail};
use drafts::{goal_text, passed_of, quoted, via_name};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::text::{Clock, clip};
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage, Within};
use janus_library::employee::Employee;
use janus_library::project::Project;
use janus_model::quote;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::goal_title;
use janus_model::record::status::RecordStatus;
use janus_model::run::origin::{NewGoal, Origin};
use janus_model::run::status::MergeState;
use janus_model::tools::common::{self, Addressee, CommonTool, DispatchArgs, SendArgs, StatusArgs, StopArgs};
use janus_model::who::{JustAgent, Team, Who};
use janus_session::InputAction;
use janus_session::action::{ActionRequest, By, RecordAction, Refused, SessionAction, SessionTarget};
use janus_session::row_title;
use serde_json::{Value, json};
use std::sync::Arc;

const DAY: i64 = 24 * 3600 * 1000;
/// How long a draft waits for the person's go.
pub const DRAFT_LIFE: i64 = DAY;
/// The longest goal the steward may write, its background in it.
const GOAL_MAX: usize = 5000;
/// How far back the runs it dispatched are listed in its prompt and on its page.
const DISPATCHED_DAYS: i64 = 7;
/// How long a chat it started, and a run once its delivery is on the branch, stay listed in its
/// prompt: neither has an end to wait for, and the person may still have more to say to it.
const STAYS_LISTED: i64 = DAY;
/// How much of a run's or a chat's title the model reads: a chat is called by its first message,
/// which can be as long as anything the person pastes.
const TITLE_SHOWN: usize = 120;

/// What `row` is called in what the model reads.
fn title(row: &RecordRow, l: Lang) -> String {
    clip(&row_title(row, l), TITLE_SHOWN)
}

/// The person's message the wake answers.
fn answering(wake: &Wake) -> Result<&Message> {
    wake.said.as_ref().context("只有回答用户的消息时才能这样做")
}

/// Whether the person passed `said` on and somebody else wrote it.
pub(crate) fn forwarded(said: &Message) -> bool {
    said.forwarded.is_some()
}

/// `answering`, for what only the person's own words decide: what they passed on does not.
fn in_their_words(wake: &Wake) -> Result<&Message> {
    let said = answering(wake)?;
    if forwarded(said) {
        bail!("这是用户转发来的话，不是用户自己说的：请用户自己说一句再处理");
    }
    Ok(said)
}

impl Steward {
    /// Set in `s` whether work handed off to each project of `asked` goes without the person's go;
    /// one to turn on has to be there.
    pub(super) fn set_auto_dispatch(
        &self,
        s: &mut Settings,
        asked: &std::collections::BTreeMap<String, bool>,
    ) -> Result<()> {
        for (id, on) in asked {
            if !on {
                s.auto_dispatch.remove(id);
            } else if self.library.find_project(id)?.is_some() {
                s.auto_dispatch.insert(id.clone());
            } else {
                bail!("项目 {id} 不存在");
            }
        }
        Ok(())
    }

    /// Project `id` is gone: its switch goes too, under `acting` as every setting is written, so
    /// it never writes back what a save meanwhile replaced.
    pub(crate) fn forget_project(&self, id: &str) {
        let kept = (|| -> Result<()> {
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            if s.auto_dispatch.remove(id) {
                self.k.db.put_app_setting(&s, now_ms())?;
            }
            Ok(())
        })();
        janus_base::config::logged(kept, "taking a deleted project out of the steward's settings");
    }

    /// Call project tool `tool` for the wake answering the person.
    pub(crate) async fn steward_project_tool(
        self: &Arc<Self>,
        wake: &mut Wake,
        tool: Tool,
        args: &Value,
        l: Lang,
    ) -> Result<String> {
        fn of<T: serde::de::DeserializeOwned>(args: &Value, l: Lang) -> Result<T> {
            common::read(args, l).map_err(|wrong| anyhow!(wrong))
        }
        match tool {
            Tool::Dispatch | Tool::Send => {
                let (args, files) = handed::taken_apart(args, l)?;
                let files = self.files_named(&files)?;
                match tool {
                    Tool::Dispatch => self.dispatch(wake, &of::<DispatchArgs>(&args, l)?, files, l),
                    _ => self.send(wake, &of::<SendArgs>(&args, l)?, &files, l).await,
                }
            }
            Tool::Status => self.status(wake, &of::<StatusArgs>(args, l)?, l),
            Tool::Stop => self.stop(wake, &of::<StopArgs>(args, l)?, l).await,
            other => bail!("没有这个工具：{other}"),
        }
    }

    /// What each run of the conversation is told with it: the runs it dispatched that have not ended, the
    /// chats it started lately and the drafts waiting, a line each, so it knows where they stand
    /// without a tool.
    pub(super) fn projects_now(&self, l: Lang) -> Result<String> {
        use RecordStatus::*;
        let mut lines: Vec<String> = vec![];
        let now = now_ms();
        for (d, row) in self.dispatched_lately()? {
            let from = match (&d.asked, d.code) {
                (Asked::FollowUp(_), _) => {
                    tr!(l, "（用户从跟进交出的）", " (passed on by the person from a follow-up)")
                }
                (_, Some(code)) => tr!(l, "（草稿 {code} 派出的）", " (sent as draft {code})"),
                (_, None) => String::new(),
            };
            // What is in a project removed since is not the steward's to move on.
            if !self.place_there(&d.to.project) {
                continue;
            }
            let to = self.passed(&d, l).words(l);
            match d.to.target() {
                DispatchTarget::Team => {
                    if matches!(row.status, Cancelled | Failed) || self.long_delivered(&row, now)? {
                        continue;
                    }
                    lines.push(format!(
                        "- {} · {to} · {} · {}{from}",
                        row.id,
                        title(&row, l),
                        self.state_line(&row, l)?
                    ));
                }
                DispatchTarget::Chat => {
                    if matches!(row.status, Cancelled | Failed) || now - d.created_at > STAYS_LISTED {
                        continue;
                    }
                    let theirs = match self.chat_taken_over(&d, &row.id)? {
                        true => tr!(l, "（用户已经接手）", " (the person took it over)"),
                        false => String::new(),
                    };
                    lines.push(format!(
                        "- {} · {to} · {} · {}{theirs}{from}",
                        row.id,
                        title(&row, l),
                        self.state_line(&row, l)?
                    ));
                }
            }
        }
        for d in self.open_drafts()? {
            let to = self.passed(&d, l).words(l);
            let code = d.code.unwrap_or_default();
            lines.push(tr!(
                l,
                "- 草稿 {code} · {to} · {} · 等用户确认",
                "- Draft {code} · {to} · {} · waits for the person's go",
                goal_title(&d.goal)
            ));
        }
        // Said when there is none too: a draft talked of earlier is not one still waiting.
        if lines.is_empty() {
            return Ok(tr!(
                l,
                "\n\n（没有等用户确认的草稿，也没有你派出、还没结束或最近交付的任务，或最近开的对话。）",
                "\n\n(No draft waits for the person's go, and no run you dispatched is under way or was delivered lately, nor a chat you started lately.)"
            ));
        }
        Ok(tr!(
            l,
            "\n\n（你派出、还没结束、最近一天交付或结果还没合并的任务，最近一天开的对话，和等用户确认的草稿；这里没有的草稿都不在等：\n{}）",
            "\n\n(Runs you dispatched that have not ended, were delivered in the last day or are not merged yet, chats you started in the last day, and drafts waiting for the person's go; a draft not here waits no more:\n{})",
            lines.join("\n")
        ))
    }
}

impl Steward {
    /// Run `row` was delivered more than `STAYS_LISTED` ago and nothing of its result is left to merge.
    fn long_delivered(&self, row: &RecordRow, now: i64) -> Result<bool> {
        if row.status != RecordStatus::Delivered {
            return Ok(false);
        }
        let Some(e) = self.k.db.last_delivery(&row.id)? else { return Ok(false) };
        let merge = e.data.as_ref().and_then(MergeState::of_delivery);
        Ok(now - e.ts > STAYS_LISTED && !merge.is_some_and(MergeState::off_branch))
    }
}

#[cfg(test)]
mod tests {
    use super::drafts::{draft_meant, draft_words};
    use super::{Project, Wake, now_ms};
    use crate::agent::work::Task;
    use crate::store::StewardDb;
    use crate::store::projects::StewardProjectsDb;
    use crate::store::projects::{Dispatch, DispatchState, DispatchTo};
    use crate::store::{Message, MessageKind, Via};
    use janus_base::lang::Lang;
    use janus_base::paths::Written;
    use janus_model::who::Who;
    use serde_json::{Value, json};

    fn draft(code: i64, said: &str, at: i64) -> Dispatch {
        Dispatch {
            id: format!("d{code}"),
            asked: crate::store::projects::Asked::Message(crate::store::projects::Said {
                id: said.into(),
                via: Via::App,
                at,
                words: String::new(),
            }),
            to: DispatchTo { project: "site".into(), who: Who::Preset("p-site".into()) },
            goal: String::new(),
            state: DispatchState::Draft,
            code: Some(code),
            run: None,
            created_at: at,
            decided_at: None,
            chat_sends: 0,
            files: vec![],
        }
    }

    fn said(at: i64) -> Message {
        Message {
            id: "u2".into(),
            kind: MessageKind::User,
            text: "不派".into(),
            at,
            via: Via::App,
            images: vec![],
            files: vec![],
            forwarded: None,
            note: String::new(),
            looked: vec![],
            calls: vec![],
            pages: vec![],
        }
    }

    #[test]
    fn a_draft_written_in_the_same_millisecond_is_one_the_person_answers() {
        let id = |d: Option<Option<Dispatch>>| d.map(|d| d.map(|d| d.id));
        let all = |_: &Dispatch| true;
        // The answer came within the millisecond the draft was kept: it still answers it.
        assert_eq!(
            id(draft_meant(vec![draft(1, "u1", 100)], all, None, &said(100), Some("u1"))),
            Some(Some("d1".into()))
        );
        assert_eq!(
            id(draft_meant(vec![draft(1, "u1", 100)], all, Some(1), &said(100), Some("u1"))),
            Some(Some("d1".into()))
        );
        // One written after the person spoke is not what they meant.
        assert_eq!(id(draft_meant(vec![draft(1, "u1", 101)], all, None, &said(100), Some("u1"))), None);
        assert_eq!(id(draft_meant(vec![draft(1, "u1", 101)], all, Some(1), &said(100), Some("u1"))), Some(None));
        // A bare answer needs the one draft, written for the message just before.
        assert_eq!(id(draft_meant(vec![draft(1, "u0", 90)], all, None, &said(100), Some("u1"))), None);
        assert_eq!(
            id(draft_meant(vec![draft(1, "u0", 90), draft(2, "u1", 95)], all, None, &said(100), Some("u1"))),
            None
        );
    }

    /// A number finds its draft whether or not it still waits, so the person hears what became of
    /// it; a bare answer counts only the drafts still waiting.
    #[test]
    fn a_number_finds_a_decided_draft_and_a_bare_answer_only_waiting_ones() {
        let id = |d: Option<Option<Dispatch>>| d.map(|d| d.map(|d| d.id));
        let sent = Dispatch { state: DispatchState::Dispatched, run: Some("r1".into()), ..draft(1, "u0", 90) };
        let waiting = |d: &Dispatch| d.state == DispatchState::Draft;
        let recent = || vec![sent.clone(), draft(2, "u1", 95)];
        assert_eq!(id(draft_meant(recent(), waiting, Some(1), &said(100), None)), Some(Some("d1".into())));
        assert_eq!(id(draft_meant(recent(), waiting, None, &said(100), Some("u1"))), Some(Some("d2".into())));
        // The same number again later: the newest is the one meant.
        let again = Dispatch { id: "d1b".into(), ..draft(1, "u1", 96) };
        assert_eq!(
            id(draft_meant(vec![sent.clone(), again], waiting, Some(1), &said(100), None)),
            Some(Some("d1b".into()))
        );
    }

    #[test]
    fn draft_words_are_read_only_when_plain() {
        assert_eq!(draft_words("派3"), Some((true, Some(3))));
        assert_eq!(draft_words(" 派 #12。"), Some((true, Some(12))));
        assert_eq!(draft_words("不派2"), Some((false, Some(2))));
        assert_eq!(draft_words("好的！"), Some((true, None)));
        assert_eq!(draft_words("派吧"), Some((true, None)));
        // What Janus tells the person to reply, and what it told them before.
        assert_eq!(draft_words("dispatch 4"), Some((true, Some(4))));
        assert_eq!(draft_words("send 4"), Some((true, Some(4))));
        assert_eq!(draft_words("确认以上草稿。"), Some((true, None)));
        // Anything more is a message for the model.
        assert_eq!(draft_words("派3个人去做"), None);
        assert_eq!(draft_words("好，不过先改一下目标"), None);
        assert_eq!(draft_words("派出所在哪"), None);
    }

    /// A draft is claimed, under the id its chat will have, before its chat is started: one that
    /// fails to start waits again, a second send of a claimed one starts nothing, one Janus
    /// stopped sending (its chat not there) waits again, and one that went stays sent.
    #[test]
    fn a_draft_is_started_once_and_one_that_failed_waits_again() {
        let (app, _) = crate::tests::ready("steward-draft-once");
        let draft = Dispatch {
            to: DispatchTo { project: String::new(), who: Who::Employee("gone".into()) },
            goal: "整理发布说明".into(),
            created_at: janus_base::util::now_ms(),
            ..draft(1, "u1", 1)
        };
        app.k.db.put_dispatch(&draft).unwrap();
        // Its employee is gone: no chat, and the draft still waits for the person.
        assert!(app.send_steward_draft("d1", Default::default(), Via::App).is_err());
        let now = app.k.db.dispatch("d1").unwrap().unwrap();
        assert_eq!((now.state, now.run, now.decided_at, now.chat_sends), (DispatchState::Draft, None, None, 0));
        // Claimed once only: a second send finds it taken and starts nothing.
        assert!(app.k.db.claim_draft(&draft, "r1", 5).unwrap());
        assert!(!app.k.db.claim_draft(&draft, "r2", 6).unwrap());
        let refused = app.send_steward_draft("d1", Default::default(), Via::App).unwrap_err();
        assert!(refused.to_string().contains("处理过"), "{refused}");
        // Left claimed by a Janus that stopped before starting it: the next check reopens it.
        app.settle_sending_drafts().unwrap();
        let now = app.k.db.dispatch("d1").unwrap().unwrap();
        assert_eq!((now.state, now.run, now.code), (DispatchState::Draft, None, Some(1)), "under its number");
        // Two that were to go without the person's go, stopped before they started: drafts for
        // their go, each with a number of its own.
        for id in ["d8", "d9"] {
            let going = Dispatch { id: id.into(), code: None, run: Some(format!("r-{id}")), ..draft.clone() };
            app.k.db.put_dispatch(&Dispatch { state: DispatchState::Sending, ..going }).unwrap();
        }
        app.settle_sending_drafts().unwrap();
        for (id, code) in [("d8", 2), ("d9", 3)] {
            let now = app.k.db.dispatch(id).unwrap().unwrap();
            assert_eq!((now.state, now.run, now.code), (DispatchState::Draft, None, Some(code)));
        }
        // Once it went, nothing reopens it.
        assert!(app.k.db.claim_draft(&draft, "r1", 7).unwrap());
        app.k.db.draft_went("d1", &[]).unwrap();
        app.settle_sending_drafts().unwrap();
        let went = app.k.db.dispatch("d1").unwrap().unwrap();
        assert_eq!((went.state, went.run.as_deref()), (DispatchState::Dispatched, Some("r1")));
    }

    /// A value Janus does not know, stored in a draft or a message (written by a newer Janus, or
    /// broken), is an error where it is read, not taken for some state it is not: a draft read
    /// as declined, a message read as the steward's.
    #[test]
    fn a_stored_state_janus_does_not_know_is_an_error_not_a_default() {
        let (app, _) = crate::tests::ready("steward-unknown-state");
        app.k.db.put_dispatch(&draft(1, "u1", 1)).unwrap();
        app.k.db.add_message(&said(2)).unwrap();
        assert_eq!(app.k.db.drafts().unwrap().len(), 1);
        assert_eq!(app.k.db.messages(0).unwrap().len(), 1);
        let poke = |sql: &str| app.k.db.conn().execute(sql, []).unwrap();
        poke("UPDATE steward_dispatches SET via = 'fax'");
        assert!(app.k.db.dispatch("d1").is_err());
        poke("UPDATE steward_dispatches SET via = 'app', state = 'later'");
        assert!(app.k.db.dispatch("d1").is_err());
        poke("UPDATE steward_messages SET kind = 'aside'");
        assert!(app.k.db.messages(0).is_err());
        poke("UPDATE steward_messages SET kind = 'user', images = 'not json'");
        assert!(app.k.db.messages(0).is_err());
    }

    /// An app with an Agent, two employees and 项目主控, and `project(name, context)` to make a project in a
    /// folder of its own.
    pub(super) fn peopled(name: &str) -> (std::path::PathBuf, std::sync::Arc<crate::Steward>) {
        let dir = janus_base::testkit::scratch::dir(name);
        let app = crate::testkit::steward(&dir);
        let agent = janus_agents::testkit::test_agent("codex-1", "codex", json!({ "options": { "controls": [] } }));
        app.k.db.put_config(janus_store::ConfigKind::Agent, "codex-1", &agent, 1).unwrap();
        for (id, name, duty) in [("ada", "Ada", "Plans the work"), ("bob", "Bob", "Writes the code")] {
            let body = json!({ "id": id, "name": name, "duty": duty, "agent": "codex-1", "lead": true });
            app.library.save_employee(&janus_base::testkit::input(body)).unwrap();
        }
        // 项目主控, as the person calls it.
        let desk = json!({ "name": "Desk", "agent": "codex-1", "seed": janus_library::testkit::seed("project-hub") });
        let desk = janus_library::testkit::test_employee("project-hub", desk);
        app.k.db.put_config(janus_store::ConfigKind::Employee, "project-hub", &desk, 1).unwrap();
        (dir, app)
    }

    pub(super) fn project(app: &crate::Steward, dir: &std::path::Path, name: &str, context: &str) -> Project {
        let folder = dir.join(name.to_lowercase());
        std::fs::create_dir_all(&folder).unwrap();
        let who = json!({ "agent": "codex-1" });
        let body = json!({ "name": name, "path": folder.written(), "who": who, "sharedContext": context });
        app.library.save_project(&janus_base::testkit::input(body)).unwrap()
    }

    /// The steward is told of every project and whether work goes there without the person's go. A project
    /// made waits for their go until they turn that off for it; one that is gone is not kept.
    #[test]
    fn the_steward_is_told_every_project_and_how_work_goes_there() {
        let (dir, app) = peopled("steward-list-projects");
        let seen = project(&app, &dir, "Site", "Deploy on Fridays");
        let quick = project(&app, &dir, "Quick", "");
        let on = |id: &str| app.steward_settings().unwrap().auto_dispatches(id);
        assert!(!on(&seen.id) && !on(&quick.id), "a project made waits for the person's go");
        assert!(!on(""), "a temporary chat has no switch");
        // A save that names a project there is not (after the others) changes nothing.
        let save = |to: Value| app.save_steward_settings(crate::testkit::typed(json!({ "autoDispatch": to })));
        assert!(save(json!({ &quick.id: true, "zz-gone": true })).is_err());
        assert!(save(json!({ "": true })).is_err(), "nor for a temporary chat");
        assert!(!on(&quick.id));
        save(json!({ &quick.id: true })).unwrap();
        let again = json!({ "id": quick.id, "name": "Quick" });
        app.library.save_project(&janus_base::testkit::input(again)).unwrap();
        assert!(on(&quick.id) && !on(&seen.id), "kept as the project is saved again");

        let all = app.overview(Lang::En).unwrap();
        for (p, goes) in [(&seen, "work is drafted for the person's go"), (&quick, "work goes at once")] {
            assert!(
                all.contains(&format!("- {} ({}) · folder {} · {goes}", p.name, p.id, p.name.to_lowercase())),
                "{all}"
            );
        }
        let prompt = app.projects_prompt(&app.steward_settings().unwrap(), Lang::En).unwrap();
        assert!(prompt.contains(&format!("- Quick ({}): starts directly\n", quick.id)), "{prompt}");
        assert!(prompt.contains(&format!("- Site ({})\n", seen.id)), "{prompt}");
        app.library.begin_deletion(&quick.id).unwrap();
        assert!(!on(&quick.id), "gone, its switch goes too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Where a goal goes: whom the person named, an Agent or a team, straight; with nobody named in a
    /// project its 项目主控, and in none the default Agent. A digital employee is no one to name, and a team
    /// needs a project. Once a message to each of them in each project. Started at once, it goes to the
    /// same.
    #[test]
    fn a_goal_goes_to_whom_the_person_named_and_else_to_who_takes_work_there() {
        let (dir, app) = peopled("steward-dispatch-to");
        let preset = json!({ "id": "", "name": "Crew", "lead": { "employee": "ada" }, "seats": [{ "employee": "ada" }, { "employee": "bob" }] });
        let crew = app.library.save_preset(&janus_base::testkit::input(preset)).unwrap().id;
        let site = project(&app, &dir, "Site", "");
        crate::testkit::set_up(&app, json!({}));
        let ask = |said: &str, project: &str, to: &str| {
            let wake = Wake::new(Task::Reply, None, Some(Message { id: said.into(), ..self::said(1) }));
            let given = |s: &str| (!s.is_empty()).then(|| s.to_string());
            let ask = super::DispatchArgs { goal: "ship".into(), project: given(project), to: given(to) };
            app.dispatch(&wake, &ask, vec![], Lang::En)
        };
        let newest = || app.k.db.drafts().unwrap().pop().unwrap().to;
        let refused = |project: &str, to: &str| ask("u1", project, to).unwrap_err().to_string();
        for who in ["Bob", "Desk", "Nobody"] {
            let why = refused("Site", who);
            assert!(why.contains("codex-1") && why.contains("Crew"), "says who there is, {who}: {why}");
        }
        assert!(refused("", "Crew").contains("团队要在项目里做，请写项目"));
        assert!(refused("Nope", "").contains("没有叫「Nope」的项目"));
        assert!(app.k.db.drafts().unwrap().is_empty(), "nothing drafted");

        let at = |project: &str, who: Who| DispatchTo { project: project.into(), who };
        let desk = at(&site.id, Who::Employee("project-hub".into()));
        let codex = || Who::Agent("codex-1".into());
        for (project, to, place, is) in [
            ("Site", "", "in the project Site, to its hub", desk.clone()),
            ("Site", "codex-1", "in the project Site, straight to codex-1", at(&site.id, codex())),
            ("Site", "Crew", "in the project Site, to the team Crew", at(&site.id, Who::Preset(crew.clone()))),
            ("", "codex-1", "a temporary chat, to codex-1", at("", codex())),
        ] {
            let said = ask("u1", project, to).unwrap();
            assert!(said.starts_with("Drafted: draft ") && said.contains(place) && !said.contains('#'), "{said}");
            assert_eq!(newest(), is);
        }
        // The same message to the same one: once, by whatever name.
        for (project, to) in [(site.id.as_str(), ""), ("Site", "codex-1"), ("Site", crew.as_str()), ("", "")] {
            let said = ask("u1", project, to).unwrap();
            assert!(said.contains("not handed out again"), "{project} {to}: {said}");
        }
        assert_eq!(app.k.db.drafts().unwrap().len(), 4);
        assert!(ask("u2", "", "").unwrap().contains("a temporary chat, to codex-1"), "another message");

        // Set to start without the person's go. This test's ports start nothing, so each is a draft again,
        // for whom it was.
        app.save_steward_settings(crate::testkit::typed(json!({ "autoDispatch": { &site.id: true } }))).unwrap();
        for (said, to, is) in [("u3", "", desk), ("u4", "Crew", at(&site.id, Who::Preset(crew.clone())))] {
            assert!(ask(said, "Site", to).unwrap().contains("could not go at once"));
            assert_eq!(newest(), is);
        }
        // The project gone, what it wrote there waits no more; the temporary chats' drafts still do.
        app.library.begin_deletion(&site.id).unwrap();
        let open = app.open_drafts().unwrap();
        assert_eq!(open.iter().map(|d| d.to.project.as_str()).collect::<Vec<_>>(), ["", ""]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person changes a draft: whom it is for holds in the project it was written for, and one moved to
    /// another says who again; the project hub's goes to whoever takes work on where it lands. A digital
    /// employee is refused, and a team in no project, whatever the app sends. A pick refused, and a
    /// chat that cannot start, leave the draft waiting.
    #[test]
    fn whom_a_draft_goes_to_changes_with_its_project() {
        let (dir, app) = peopled("steward-draft-edit");
        let site = project(&app, &dir, "Site", "");
        let team = json!({ "team": { "lead": { "employee": "ada" }, "seats": [{ "employee": "ada" }, { "employee": "bob" }] } });
        crate::testkit::set_up(&app, json!({}));
        let claude = janus_agents::testkit::test_agent("cc", "codex", json!({ "options": { "controls": [] } }));
        app.k.db.put_config(janus_store::ConfigKind::Agent, "cc", &claude, 1).unwrap();
        let to = DispatchTo { project: String::new(), who: Who::Agent("cc".into()) };
        let write = |to: &DispatchTo| {
            app.k.db.conn().execute("DELETE FROM steward_dispatches", []).unwrap();
            let d = Dispatch { to: to.clone(), created_at: now_ms(), goal: "ship".into(), ..draft(1, "u1", 1) };
            app.k.db.put_dispatch(&d).unwrap();
        };
        write(&to);
        let send = |edit: Value| {
            let why = app.send_steward_draft("d1", crate::testkit::typed(edit), Via::App).unwrap_err().to_string();
            (why, app.k.db.dispatch("d1").unwrap().unwrap())
        };
        let view = app.steward_view(Lang::En, None).unwrap()["projects"].clone();
        assert_eq!(
            view["projectHub"],
            json!({ "who": { "employee": "project-hub" }, "name": "Desk", "problem": null })
        );
        let row = &view["drafts"][0];
        assert_eq!((&row["project"], &row["projectName"]), (&json!(""), &json!("Temporary chat")));
        assert_eq!(row["to"], "A temporary chat with cc");
        assert_eq!((&row["who"], &row["whoName"]), (&json!({ "agent": "cc" }), &json!("cc")));
        for (edit, refused) in [
            (json!({ "who": team }), "团队要在项目里做"),
            (json!({ "who": { "employee": "ada" } }), "只能交给 Agent 或团队"),
            (json!({ "project": "nope" }), "没有这个项目"),
            (json!({ "project": site.id, "who": { "employee": "ada" } }), "只能交给 Agent 或团队"),
            (json!({ "project": site.id }), "请选在这里交给谁"),
        ] {
            let (why, d) = send(edit);
            assert!(why.contains(refused) && d.state == DispatchState::Draft && d.to == to, "{why}: {:?}", d.to);
        }
        // This test's port starts no chat: each waits again, as the person left it.
        let desk = DispatchTo { project: site.id.clone(), who: Who::Employee("project-hub".into()) };
        let named = DispatchTo { project: site.id.clone(), who: Who::Agent("cc".into()) };
        assert_eq!(send(json!({ "project": site.id, "who": { "agent": "cc" } })).1.to, named);
        assert_eq!(send(json!({})).1.to, named, "whom the person named stays");
        let of_team = send(json!({ "project": site.id, "who": team })).1.to;
        assert!(matches!(of_team.who, Who::Team(_)), "{of_team:?}");
        assert_eq!(send(json!({ "project": site.id, "who": { "employee": "project-hub" } })).1.to, desk);
        let (_, out) = send(json!({ "project": "" }));
        assert!(out.to.project.is_empty() && matches!(out.to.who, Who::Agent(_)), "{:?}", out.to);
        write(&to);
        assert_eq!(send(json!({})).1.to, to, "as it was written");
        // 项目主控 can take none: the draft says so before it is sent, and stays.
        write(&desk);
        let mut off = app.k.db.get_config(janus_store::ConfigKind::Employee, "project-hub").unwrap().unwrap();
        off["agent"] = json!("");
        app.k.db.put_config(janus_store::ConfigKind::Employee, "project-hub", &off, 2).unwrap();
        let problem = app.steward_view(Lang::En, None).unwrap()["projects"]["projectHub"]["problem"].clone();
        assert!(problem.as_str().unwrap().contains("还没有绑定 Agent"), "{problem}");
        let (why, d) = send(json!({}));
        assert!(why.contains("还没有绑定 Agent") && (d.state, &d.to) == (DispatchState::Draft, &desk), "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A project's run and a chat the steward started there are moved on until the project is
    /// removed, then only seen; a temporary chat it started always is, a chat of the person's never.
    #[test]
    fn what_is_in_a_project_removed_is_only_seen() {
        use janus_kernel::testkit::TestRecords;
        use janus_model::record::{RecordKind, SoloKind};
        let (dir, app) = peopled("steward-project-off");
        let site = project(&app, &dir, "Site", "");
        let of = json!({ "project": { "id": site.id, "name": "Site", "path": site.path } });
        app.k.db.insert_record("r-goal", RecordKind::Goal, "ship", &site.path, &of, 1).unwrap();
        for (id, project) in [("r-chat", site.id.as_str()), ("r-temp", ""), ("r-mine", "-")] {
            app.k.db.insert_record(id, RecordKind::Solo(SoloKind::Chat), "look", "/tmp", &json!({}), 1).unwrap();
            if project != "-" {
                let to = DispatchTo { project: project.into(), who: Who::Employee("ada".into()) };
                let d = Dispatch { id: format!("d-{id}"), to, run: Some(id.into()), ..draft(1, "u1", 1) };
                app.k.db.put_dispatch(&Dispatch { state: DispatchState::Dispatched, ..d }).unwrap();
            }
        }
        let acts =
            || ["r-goal", "r-chat", "r-temp", "r-mine"].map(|run| app.held(run).is_ok() && app.acting_on(run).is_ok());
        assert_eq!(acts(), [true, true, true, false]);
        app.library.begin_deletion(&site.id).unwrap();
        assert_eq!(acts(), [false, false, true, false]);
        for run in ["r-goal", "r-chat"] {
            let why = app.acting_on(run).err().unwrap().to_string();
            assert!(why.contains("项目已经不在了"), "{why}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A temporary chat the steward started goes by the project it was put in since, whatever its dispatch says of where it began; and once others were brought in it is a team's
    /// run of that project, in the prompt, on the page and for what it says.
    #[test]
    fn a_chat_the_steward_started_goes_by_where_it_is_and_what_it_is_now() {
        use super::messages::Noted;
        use crate::store::projects::TeamMessageKind;
        use janus_base::text::Clock;
        use janus_kernel::records::RecordsDb;
        use janus_kernel::testkit::TestRecords;
        use janus_model::record::{RecordKind, SoloKind};
        let (dir, app) = peopled("steward-chat-moved");
        let site = project(&app, &dir, "Site", "");
        let of = json!({ "project": { "id": site.id, "name": "Site", "path": site.path } });
        for (id, kind) in [("r-put", RecordKind::Solo(SoloKind::Chat)), ("r-team", RecordKind::Goal)] {
            app.k.db.insert_record(id, kind, "look", &site.path, &of, 1).unwrap();
            let to = DispatchTo { project: String::new(), who: Who::Employee("ada".into()) };
            let d = Dispatch { id: format!("d-{id}"), to, run: Some(id.into()), ..draft(1, "u1", now_ms()) };
            app.k.db.put_dispatch(&Dispatch { state: DispatchState::Dispatched, ..d }).unwrap();
        }
        let s = app.steward_settings().unwrap();
        assert!(app.acting_on("r-put").is_ok() && app.acting_on("r-team").is_ok());
        let tail = app.projects_now(Lang::Zh).unwrap();
        assert!(
            tail.contains("- r-put · 「Site」项目里和 Ada 的对话") && tail.contains("- r-team · 「Site」项目"),
            "{tail}"
        );
        let view = app.projects_view(&s, &Clock { now: now_ms(), zone: jiff::tz::TimeZone::UTC }, Lang::Zh).unwrap();
        let sent = view["dispatched"].as_array().unwrap();
        let page =
            |id: &str| sent.iter().map(|d| (&d["run"], &d["solo"])).find(|(run, solo)| *run == id || *solo == id);
        assert_eq!(page("r-put"), Some((&Value::Null, &json!("r-put"))));
        assert_eq!(page("r-team"), Some((&json!("r-team"), &Value::Null)));
        // What it says is told by the same: as the steward's own while the project is there.
        let told = |id: &str| {
            let row = app.k.db.record(id).unwrap().unwrap();
            let noted = app.noted(TeamMessageKind::Question, &row).unwrap();
            matches!(noted, Some(Noted::Dispatched(_)))
        };
        assert!(told("r-put") && told("r-team"));
        app.library.begin_deletion(&site.id).unwrap();
        assert!(!told("r-put") && !told("r-team"));
        let why = app.acting_on("r-put").err().unwrap().to_string();
        assert!(why.contains("项目已经不在了"), "{why}");
        let tail = app.projects_now(Lang::Zh).unwrap();
        assert!(!tail.contains("r-put") && !tail.contains("r-team"), "{tail}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A delivered run stays in the prompt for a day, and for as long as its result is not merged.
    #[test]
    fn a_delivered_run_leaves_the_prompt_once_merged_and_a_day_old() {
        use janus_kernel::records::RecordsDb;
        use janus_kernel::testkit::TestRecords;
        use janus_model::record::RecordKind;
        use janus_model::record::log::Event;
        use janus_model::testkit::{Log, ev};
        let (dir, app) = peopled("steward-delivered-listed");
        let site = project(&app, &dir, "Site", "");
        let of = json!({ "project": { "id": site.id, "name": "Site", "path": site.path } });
        let days = |n: i64| now_ms() - n * super::DAY - 1_000;
        for (id, at, merge) in [("r-old", days(2), "merged"), ("r-held", days(2), "held"), ("r-new", days(0), "merged")]
        {
            app.k.db.insert_record(id, RecordKind::Goal, "look", &site.path, &of, 1).unwrap();
            app.k.db.set_run_status(id, super::RecordStatus::Delivered).unwrap();
            let mut log = Log::default();
            log.add(ev("run.delivered").actor("lead").data(json!({ "summary": "ok", "merge": { "state": merge } })));
            let e = Event { record_id: id.into(), ts: at, ..log.events[0].clone() };
            app.k.db.insert_event(&e).unwrap();
            let to = DispatchTo { project: site.id.clone(), who: Who::Employee("ada".into()) };
            let d = Dispatch { id: format!("d-{id}"), to, run: Some(id.into()), ..draft(1, "u1", now_ms()) };
            app.k.db.put_dispatch(&Dispatch { state: DispatchState::Dispatched, ..d }).unwrap();
        }
        let tail = app.projects_now(Lang::Zh).unwrap();
        assert!(!tail.contains("r-old") && tail.contains("- r-held ") && tail.contains("- r-new "), "{tail}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A follow-up the person passes on goes where they say, and to a chat with that project's
    /// Agent when they name no one; a team needs a project. One that cannot start is as it was.
    #[test]
    fn a_follow_up_goes_where_the_person_says() {
        use crate::store::wiki::{FollowUp, NotedBy, Standing, WikiDb};
        let (dir, app) = peopled("steward-follow-up-to");
        let team = json!({ "team": { "lead": { "employee": "ada" }, "seats": [{ "employee": "ada" }, { "employee": "bob" }] } });
        let site = project(&app, &dir, "Site", "");
        let f = FollowUp {
            id: "t1".into(),
            text: "ship".into(),
            due: None,
            standing: Standing::Open,
            created_at: 1,
            by: NotedBy::Steward,
            project: None,
            page: None,
            sent: None,
        };
        app.k.db.add_follow_up(&f).unwrap();
        let send = |ask: Value| app.send_follow_up("t1", crate::testkit::typed(ask)).unwrap_err().to_string();
        assert!(send(json!({ "goal": "ship", "who": team })).contains("交给团队要选一个项目"));
        assert!(send(json!({ "goal": "ship", "project": "nope" })).contains("没有这个项目"));
        // A team named reaches the queue, which takes none in this test.
        assert!(send(json!({ "goal": "ship", "project": site.id, "who": team })).contains("no goal runs"));
        assert_eq!(app.k.db.follow_up("t1").unwrap().unwrap(), f, "as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
