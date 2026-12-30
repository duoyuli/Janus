//! The board a goal's lead and collaborators share: its tools (`tools`), the lead's (`lead`, and `rework` for the subtasks already there) and a
//! collaborator's (`member`), of whoever critiques the work (`critic`), what it tells the lead (`entries`), what a session reads of it
//! (`views`) and how a subtask is being done (`activity`). The `janus` server a session reaches serves them (`definitions`, `lines`,
//! `Runs::board_tool`) beside the tools its holder adds.

pub mod activity;
pub mod critic;
pub mod entries;
pub mod lead;
pub mod member;
pub mod rework;
pub mod tools;
pub mod views;

use crate::Runs;
use crate::orchestrator::Run;
use janus_agents::kinds::BoardWait;
use janus_base::lang::Lang;
use janus_model::session::SessionKey;
use janus_model::tools::Toolset;
use serde_json::Value;
use std::sync::Arc;
use tools::{CriticTool, LeadTool, MemberTool};

/// The board tools of `set`, described in `lang`; `attempts` is how many subtasks a run works on
/// at once, which the lead's `orchestrate` states, and `wait` how its lead waits for the board.
/// The sets of a Solo have none.
pub fn definitions(set: Toolset, lang: Lang, attempts: usize, wait: &BoardWait) -> Vec<Value> {
    match set {
        Toolset::Lead => LeadTool::ALL.iter().map(|t| t.definition(lang, attempts, wait)).collect(),
        Toolset::Member => MemberTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        Toolset::Critic => CriticTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        Toolset::Loop(_) | Toolset::Chat(_) => Vec::new(),
    }
}

/// What `initialize` says of the board tools of `set`, one line each.
pub fn lines(set: Toolset) -> &'static [(&'static str, &'static str)] {
    match set {
        Toolset::Lead => LeadTool::LINES,
        Toolset::Member => MemberTool::LINES,
        Toolset::Critic => CriticTool::LINES,
        Toolset::Loop(_) | Toolset::Chat(_) => &[],
    }
}

impl Runs {
    /// A call of board tool `name` from the session in `seat` of `run`, whose set is `set`; its
    /// error is the text the agent reads. `None` when the set has no such tool.
    pub async fn board_tool(
        self: &Arc<Self>,
        run: &Arc<Run>,
        seat: &SessionKey,
        set: Toolset,
        name: &str,
        args: &Value,
    ) -> Option<Result<String, String>> {
        Some(match set {
            Toolset::Lead => match LeadTool::parse(name)? {
                LeadTool::Orchestrate => self.board_orchestrate(run, args),
                LeadTool::Send => self.board_send(run, args),
                LeadTool::Status => self.board_status(run, None, args),
                LeadTool::Stop => self.board_stop(run, args),
                LeadTool::Ask => self.board_ask_dispatcher(run, args),
                LeadTool::Wait => self.board_wait(run, args).await,
                LeadTool::Amend => self.board_amend(run, args),
                LeadTool::Issues => self.board_issues(run, args),
                LeadTool::SettleQuestions => self.sessions.settle_questions(&**run, args),
            },
            Toolset::Member => {
                let SessionKey::Subtask(subtask) = seat else { return None };
                match MemberTool::parse(name)? {
                    MemberTool::BoardPost => self.board_post(run, subtask, args),
                    MemberTool::Status => self.board_status(run, Some(subtask), args),
                    MemberTool::Submit => self.board_submit(run, subtask, args),
                    MemberTool::Ask => self.board_ask(run, subtask, args),
                }
            }
            Toolset::Critic => {
                let SessionKey::Subtask(critique) = seat else { return None };
                match CriticTool::parse(name)? {
                    CriticTool::ReportIssues => self.board_report_issues(run, critique, args),
                }
            }
            Toolset::Loop(_) | Toolset::Chat(_) => return None,
        })
    }
}
