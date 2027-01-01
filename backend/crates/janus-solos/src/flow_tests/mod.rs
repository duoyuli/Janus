//! The Solos end to end against a scripted ACP agent (testdata/fake_acp.py), with the Solos alone
//! behind them and no goal run: chats and their turns, what a chat needs to start, Loops that
//! dispatch nothing, a restart's recovery of them, and the project memory as the person edits it.
//! What needs goal runs (a Loop's dispatches, consolidations told what runs merged back), a
//! record's view or the rest of the service is tested in the service's flow tests (`src/tests/flow/`).

use crate::Solos;
use crate::memory::store::MemoryDb;
use anyhow::Result;
use janus_base::util::now_ms;
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::{RecordKind, SoloKind};
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

// The flows of each area live in their own files under `flow_tests/`, the harness in `harness.rs`.
mod harness;
use harness::*;

mod as_it_comes;
mod background;
mod chat_copies;
mod chats;
mod dispatches;
mod loop_hands;
mod loop_settings;
mod loop_times;
mod loops;
mod memory;
mod memory_history;
mod plan_mode;
mod project_chats;
mod quota;
mod reopening;
mod signals;
