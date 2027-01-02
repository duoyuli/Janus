//! The service end to end against a scripted ACP agent (testdata/fake_acp.py): the flows that
//! need more than goal runs or the Solos alone (a record's view and page, the inbox, the lists and
//! the global stream, chats and Loops beside goal runs, project memory told what runs merged back,
//! the steward). Goal runs' own flows are in the `janus-runs` package and the Solos' in
//! `janus-solos`; all share the session layer's harness (`janus_session::testkit::flow`), with
//! goal runs' helpers beside it (`janus_runs::testkit::flow`).

use crate::app::{App, test_app_with};
use anyhow::Result;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::RecordStatus;
use janus_model::run::origin::NewGoal;
use janus_model::session::SessionKey;
use janus_runs::orchestrator::*;
use janus_session::Owner;
use janus_session::acp::client::AcpConn;
use janus_session::action::Refused;
use janus_session::mcp::session_token;
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

// The flows of each area live in their own files under `tests/flow/`, the service's harness in
// `harness.rs`.
mod harness;
use harness::*;

mod actions;
mod agent_env;
mod artifacts;
mod auto;
mod board_rules;
mod chat_copies;
mod chats;
mod collaboration;
mod computer_use;
mod crew;
mod deleting;
mod delivery;
mod dispatched_asks;
mod dispatches;
mod employees_tidy;
mod files;
mod get_started;
mod home_readme;
mod inbox;
mod janus_tools;
mod lead;
mod library_router;
mod looks;
mod loops;
mod memory;
mod memory_commits;
mod memory_delivered;
mod memory_follow_up;
mod memory_history;
mod memory_made_up;
mod mentions;
mod messages;
mod native_wait;
mod pi;
mod plan_mode;
mod project_chats;
mod project_deletion;
mod project_hub_upgrade;
mod queue;
mod quota;
mod replies;
mod retract;
mod rewind;
mod rework;
mod seats;
mod sidebar;
mod start;
mod steward;
mod steward_auto_dispatch;
mod steward_catch_up;
mod steward_chats;
mod steward_files;
mod steward_health;
mod steward_hub;
mod steward_named;
mod steward_shown;
mod steward_telegram;
mod steward_turn_git;
mod subagents;
mod subtasks;
mod system;
mod unresolved;
mod usage;
mod waiting;
mod worktrees;
