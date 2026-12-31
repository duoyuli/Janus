//! What the library knows of an MCP server without a run: what it said of itself and the tools
//! it listed (its card), kept on disk for its revision, and preparing it ahead of its runs
//! (`App::warm_mcp`), which writes the first card. The router of each run reads and renews the
//! same cards (`janus_session::router`).

use super::client::{Backend, Said};
use super::era::Era;
use super::open::Opening;
use crate::Library;
use crate::{McpServer, Resource, Warm, Warming};
use anyhow::Result;
use janus_base::zh;
use janus_kernel::Change;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How long a server may take to start (a first `npx -y` downloads its package) and to answer
/// `initialize` or `tools/list`.
pub const START_WAIT: Duration = Duration::from_secs(120);
/// How long preparing a server ahead of its runs may take: a first `npx -y` or `uvx` download of a
/// large package, once.
const WARM_WAIT: Duration = Duration::from_secs(10 * 60);

/// What the router knows of one server without starting it: what it said of itself, the tools it
/// listed and how it speaks MCP, kept on disk for the server's revision.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Card {
    #[serde(flatten)]
    pub said: Said,
    pub tools: Vec<Value>,
    /// How it is spoken to at its next start; none until it is found out, and for the SSE
    /// transport, which has one way only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub era: Option<Era>,
}

/// Whether the router can call the tool: one that only runs as a task (`execution.taskSupport`
/// `required`, MCP 2025-11-25) needs task-augmented calls, which the router does not make.
pub fn callable(tool: &Value) -> bool {
    tool["execution"]["taskSupport"] != "required"
}

impl Library {
    /// Prepare a server ahead of its runs: start a command once in its own sandbox (or connect to a
    /// URL), ask its tools, let it go. A command's package download lands in the sandbox, which
    /// runs reuse, so a run's start stays within the time agents give an MCP server; what it said
    /// of itself and the tools it gave are what the router describes and finds without starting
    /// it; and a server that can't start (a wrong command or address, a missing or wrong value)
    /// shows in the library now rather than in a run. Takes as long as it needs, in the background;
    /// the library shows how it went (`warm`).
    pub fn warm_mcp(self: &Arc<Self>, id: &str) {
        let Ok(item) = self.item(id) else { return };
        let crate::Body::Mcp { server } = item.body.clone() else { return };
        let revision = item.revision.clone();
        let mut warm = self.state.warm.lock().unwrap();
        // The same revision once at a time; an older one being prepared is stopped.
        match warm.get(&item.id) {
            Some(w) if w.state == (Warm::Preparing { revision: revision.clone() }) => return,
            Some(w) => w.task.abort(),
            None => {}
        }
        let app = self.clone();
        let preparing = Warm::Preparing { revision: revision.clone() };
        let task = tokio::spawn(async move {
            let mut sandbox = app.k.cfg.layout.server_sandbox(&item.id);
            let cwd = sandbox.tmp.join("warm");
            if let Err(e) = app.agents.link_host(&mut sandbox, None) {
                janus_base::config::log(format!("没能读出共享的本机环境：{e:#}"));
            }
            let log = app.k.cfg.layout.library_log(&item.id);
            let got: Result<Card> = async {
                // Only a command runs here; a URL server needs no folder on this machine.
                if matches!(server, McpServer::Stdio { .. }) {
                    std::fs::create_dir_all(&cwd)?;
                }
                let b = Backend::start(Opening {
                    server: &server,
                    values: &app.mcp_values(&item.id),
                    sandbox: &sandbox,
                    cwd: &cwd,
                    log: &|| janus_base::util::open_log(&log),
                    // Added, changed or prepared again by the person: found out anew.
                    known: None,
                    wait: WARM_WAIT,
                    lang: app.k.language(),
                })
                .await?;
                let tools = b.tools(START_WAIT).await;
                let said = b.introduction(START_WAIT).await;
                b.stop();
                Ok(Card { said, tools: tools?, era: b.era() })
            }
            .await;
            // One at a time with the library's edits: a server deleted or changed meanwhile gets no
            // card, and this result only stands for its own revision.
            let _edits = app.state.lock.lock().await;
            if !app.item(&item.id).is_ok_and(|now| now.revision == revision) {
                return;
            }
            let done = match got {
                Ok(card) => {
                    app.remember_card(&item, &card);
                    Warm::Ready { revision: revision.clone(), tools: card.tools.iter().filter(|t| callable(t)).count() }
                }
                Err(err) => Warm::Failed { revision: revision.clone(), error: format!("{err:#}") },
            };
            if let Some(w) = app.state.warm.lock().unwrap().get_mut(&item.id)
                && w.state.revision() == revision
            {
                w.state = done;
                let _ = app.k.changes.send(Change::Library);
            }
        });
        warm.insert(id.to_string(), Warming { state: preparing, task });
    }

    /// The card a server last gave, kept for its revision: what describing and listing show without
    /// starting it.
    fn card_path(&self, item: &Resource) -> PathBuf {
        self.k.cfg.layout.mcp_tools(&item.id).join(format!("{}.json", item.revision))
    }

    pub fn card(&self, item: &Resource) -> Option<Card> {
        serde_json::from_slice(&std::fs::read(self.card_path(item)).ok()?).ok()
    }

    /// How server `item` turned out to speak MCP when it was started, noted on its card when that is
    /// new. A server without a card gets it with its first one (`remember_card`).
    pub fn note_era(&self, item: &Resource, era: Option<Era>) {
        let Some(era) = era else { return };
        if let Some(card) = self.card(item).filter(|c| c.era != Some(era)) {
            self.remember_card(item, &Card { era: Some(era), ..card });
        }
    }

    /// The tools `item` listed the last time it ran (its card), those the router can call: what
    /// the library and a session's resources show without starting it. None before it first ran.
    pub(crate) fn mcp_tools_listed(&self, item: &Resource) -> Vec<crate::McpTool> {
        let tools = self.card(item).map(|c| c.tools).unwrap_or_default();
        tools
            .iter()
            .filter(|t| callable(t))
            .map(|t| crate::McpTool {
                name: t["name"].as_str().unwrap_or_default().to_string(),
                description: t["description"].as_str().unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// A process's own card, written down for describing and listing without starting it next
    /// time. Only the current revision's card is kept: an older one is never read again.
    pub fn remember_card(&self, item: &Resource, card: &Card) {
        let path = self.card_path(item);
        let dir = self.k.cfg.layout.mcp_tools(&item.id);
        // Written whole: a run reading it meanwhile never sees half a card.
        if let Err(err) = janus_base::util::write_whole(&path, &serde_json::to_vec(card).unwrap_or_default()) {
            janus_base::config::log(zh!("记不下 {} 的工具列表：{err:#}", item.name));
        }
        for old in std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path() != path && !e.file_name().to_string_lossy().starts_with('.'))
        {
            let _ = janus_base::sys::remove_file(old.path());
        }
    }
}
